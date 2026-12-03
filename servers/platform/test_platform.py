#!/usr/bin/env python3
import hashlib
import http.client
import json
import os
import tempfile
import threading
import time
import unittest
from pathlib import Path

from platform_server import Store, Server, Refused
from node_agent import report

PASSWORD="a-local-test-password"
def identity(ch):
    key=bytes([ch])*32
    return hashlib.sha256(key).hexdigest(),key.hex()

def snapshot(*ids):
    return {"schema":1,"capacity":128,"occupied_slots":len(ids),"registered_connections":len(ids),"online_ids":list(ids),"pending_routes":0,"approved_routes":0}

class PlatformTest(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.root=Path(self.tmp.name)
        self.store=Store(self.root/"db.sqlite3")
        self.store.add_user(None,"root","admin",PASSWORD)
        self.store.add_user("root","viewer","viewer",PASSWORD)
        self.one=self.store.add_node("root",{"name":"tokyo","region":"jp","endpoint":"wss://tokyo.example.invalid/v1/ws","server_id":"1"*64})
        self.two=self.store.add_node("root",{"name":"seoul","region":"kr","endpoint":"wss://seoul.example.invalid/v1/ws","server_id":"2"*64})
        self.id,self.key=identity(1)
        self.id2,self.key2=identity(2)
        self.store.add_device("root",{"id":self.id,"public_key":self.key,"label":"Laptop","owner":"viewer","node":"tokyo"})
        self.store.add_device("root",{"id":self.id2,"public_key":self.key2,"label":"Desktop","owner":"root","node":"seoul"})
    def tearDown(self):
        self.tmp.cleanup()
    def test_roles_revocation_and_persistence(self):
        login=self.store.login("viewer",PASSWORD)
        self.assertEqual(self.store.auth(login["token"]),("viewer","viewer"))
        data=self.store.dashboard("viewer","viewer")
        self.assertEqual([d["id"] for d in data["devices"]],[self.id])
        self.assertFalse(data["accounts"])
        self.assertFalse(data["audit"])
        with self.assertRaises(Refused):
            self.store.allowlist("tokyo","viewer")
        with self.assertRaises(Refused):
            self.store.add_user("viewer","other","admin",PASSWORD)
        self.store.disable_user("root",{"name":"viewer"})
        with self.assertRaises(Refused):
            self.store.auth(login["token"])
        reopened=Store(self.root/"db.sqlite3")
        self.assertEqual(len(reopened.dashboard("root","admin")["devices"]),2)
        with self.assertRaises(Refused):
            reopened.add_user(None,"second","admin",PASSWORD)
        if os.name=="posix":
            self.assertEqual((self.root/"db.sqlite3").stat().st_mode & 0o777,0o600)
    def test_two_shards_stage_revision_and_tokens(self):
        self.assertEqual(self.store.allowlist("tokyo","root")["allowlist"],self.id+"\n")
        self.assertEqual(self.store.allowlist("seoul","root")["allowlist"],self.id2+"\n")
        with self.assertRaises(Refused):
            self.store.report(self.one["node_token"],{"node":"seoul","snapshot":snapshot(self.id2)})
        self.store.report(self.one["node_token"],{"node":"tokyo","snapshot":snapshot(self.id,self.id2)})
        self.store.report(self.two["node_token"],{"node":"seoul","snapshot":snapshot(self.id2)})
        dash=self.store.dashboard("root","admin")
        self.assertTrue(all(d["online"] for d in dash["devices"]))
        self.assertEqual(next(n for n in dash["nodes"] if n["name"]=="tokyo")["metrics"]["unmapped_online"],1)
        self.store.update_device("root",{"id":self.id,"revision":1,"label":"Laptop","owner":"viewer","node":"seoul","enabled":True})
        with self.assertRaises(Refused):
            self.store.update_device("root",{"id":self.id,"revision":1,"label":"Old","owner":"viewer","node":"tokyo","enabled":True})
        with self.assertRaises(Refused):
            self.store.allowlist("tokyo","root")
        self.assertEqual(set(self.store.allowlist("seoul","root")["allowlist"].split()),{self.id,self.id2})
        rotated=self.store.rotate_node("root",{"name":"tokyo"})
        with self.assertRaises(Refused):
            self.store.report(self.one["node_token"],{"node":"tokyo","snapshot":snapshot()})
        self.store.report(rotated["node_token"],{"node":"tokyo","snapshot":snapshot()})
        with self.store.connect() as db:
            db.execute("UPDATE nodes SET seen=?",(int(time.time())-60,))
        self.assertTrue(all(n["state"]=="stale" and n["metrics"] is None for n in self.store.dashboard("root","admin")["nodes"]))
        with self.assertRaises(Refused):
            self.store.report(rotated["node_token"],{"node":"tokyo","snapshot":dict(snapshot(),capacity=-1)})
        with self.assertRaises(Refused):
            self.store.add_device("root",{"id":"3"*64,"public_key":self.key,"label":"Bad","owner":"root","node":"tokyo"})
    def test_real_http_auth_and_agent(self):
        with Server(("127.0.0.1",0),self.store) as server:
            t=threading.Thread(target=server.serve_forever,daemon=True)
            t.start()
            origin=server.origin
            def call(path,body=None,token=None,origin_override=origin,host=None):
                headers={}
                if body is not None:
                    headers["Content-Type"]="application/json"
                    if origin_override is not None:
                        headers["Origin"]=origin_override
                if token:
                    headers["Authorization"]="Bearer "+token
                if host:
                    headers["Host"]=host
                with_response=http.client.HTTPConnection("127.0.0.1",server.server_port,timeout=5)
                try:
                    with_response.request("POST" if body is not None else "GET",path,None if body is None else json.dumps(body),headers)
                    response=with_response.getresponse()
                    return response.status,response.read(),response.getheader("Content-Security-Policy")
                finally:
                    with_response.close()
            try:
                status,body,csp=call("/")
                self.assertEqual(status,200)
                self.assertIn(b"EX Remote",body)
                self.assertIn("frame-ancestors 'none'",csp)
                self.assertEqual(call("/",host="bad.example")[0],403)
                self.assertEqual(call("/api/dashboard")[0],401)
                self.assertEqual(call("/api/login",{"name":"root","password":PASSWORD},origin_override="http://bad.example")[0],403)
                status,body,_=call("/api/login",{"name":"viewer","password":PASSWORD})
                self.assertEqual(status,200)
                viewer=json.loads(body)["token"]
                self.assertEqual(call("/api/allowlist/export",{"node":"tokyo"},viewer)[0],403)
                self.assertEqual(call("/api/dashboard",token=self.one["node_token"])[0],401)
                self.assertEqual(call("/api/node/report",{"node":"tokyo","snapshot":snapshot(self.id)},self.one["node_token"])[0],403)
                tok=self.root/"node-token"; tok.write_text(self.one["node_token"]);tok.chmod(0o600)
                snap=self.root/"signaling-metrics.json";snap.write_text(json.dumps(snapshot(self.id)));snap.chmod(0o600)
                report(origin,"tokyo",tok,snap)
                status,body,_=call("/api/dashboard",token=viewer)
                self.assertEqual(status,200)
                self.assertTrue(json.loads(body)["devices"][0]["online"])
                os.utime(snap,(time.time()-60,time.time()-60))
                with self.assertRaises(ValueError):
                    report(origin,"tokyo",tok,snap)
                self.assertEqual(call("/api/logout",{},viewer)[0],200)
                self.assertEqual(call("/api/dashboard",token=viewer)[0],401)
            finally:
                server.shutdown()
                t.join(3)

if __name__=="__main__":
    unittest.main()
