#!/usr/bin/env python3
"""EX Remote M14 local management plane. No media, device secrets or live grants."""
import argparse
import contextlib
import getpass
import hashlib
import hmac
import http.server
import json
import os
import re
import secrets
import sqlite3
import stat
import threading
import time
from pathlib import Path
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parent
MAX_BODY = 32768
SESSION_TTL = 3600
REPORT_TTL = 30
ITERATIONS = 600_000
HEX = re.compile(r"[0-9a-f]{64}\Z")
NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9_.-]{0,63}\Z")
SCHEMA = """
CREATE TABLE IF NOT EXISTS accounts(name TEXT PRIMARY KEY, role TEXT NOT NULL CHECK(role IN ('admin','viewer')), salt BLOB NOT NULL, password BLOB NOT NULL, enabled INTEGER NOT NULL DEFAULT 1);
CREATE TABLE IF NOT EXISTS sessions(token TEXT PRIMARY KEY, account TEXT NOT NULL REFERENCES accounts(name), expiry INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS nodes(name TEXT PRIMARY KEY, region TEXT NOT NULL, endpoint TEXT NOT NULL UNIQUE, server_id TEXT NOT NULL UNIQUE, token TEXT NOT NULL UNIQUE, seen INTEGER, metrics TEXT);
CREATE TABLE IF NOT EXISTS devices(id TEXT PRIMARY KEY, public_key TEXT NOT NULL, label TEXT NOT NULL, owner TEXT NOT NULL REFERENCES accounts(name), node TEXT NOT NULL REFERENCES nodes(name), enabled INTEGER NOT NULL, revision INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS audit(id INTEGER PRIMARY KEY, at INTEGER NOT NULL, actor TEXT NOT NULL, action TEXT NOT NULL, target TEXT NOT NULL);
"""
class Refused(Exception):
    def __init__(self, status, message):
        super().__init__(message)
        self.status = status

def require(ok, message="invalid request", status=400):
    if not ok:
        raise Refused(status, message)

def name(value):
    require(isinstance(value,str) and NAME.fullmatch(value), "invalid name")
    return value

def hexid(value):
    require(isinstance(value,str) and HEX.fullmatch(value) and value!="0"*64, "invalid identity")
    return value

def label(value):
    require(isinstance(value,str) and 1<=len(value)<=100 and value.strip()==value and value.isprintable(), "invalid label")
    return value

def keys(value, required):
    require(isinstance(value,dict) and set(value)==set(required), "unexpected fields")

def endpoint(value):
    require(isinstance(value,str) and 1<=len(value)<=512 and value.isascii() and not any(ch.isspace() for ch in value), "invalid endpoint")
    try:
        p=urlsplit(value)
        require(p.scheme=="wss" and p.hostname and p.path=="/v1/ws" and not p.username and not p.password and not p.query and not p.fragment and "@" not in p.netloc and p.port!=0, "require exact WSS /v1/ws endpoint")
    except ValueError:
        raise Refused(400,"invalid endpoint")
    return value

def digest(value):
    return hashlib.sha256(value.encode("ascii")).hexdigest()

def password_hash(password,salt):
    require(isinstance(password,str) and 12<=len(password)<=256,"password must contain 12–256 characters")
    try:
        raw=password.encode("utf-8")
    except UnicodeError:
        raise Refused(400,"invalid password text")
    return hashlib.pbkdf2_hmac("sha256",raw,salt,ITERATIONS)

def audit(db,actor,action,target):
    db.execute("INSERT INTO audit(at,actor,action,target) VALUES(?,?,?,?)",(int(time.time()),actor,action,target))
    db.execute("DELETE FROM audit WHERE id <= (SELECT COALESCE(MAX(id),0)-10000 FROM audit)")

def require_admin(db,actor):
    require(db.execute("SELECT 1 FROM accounts WHERE name=? AND role='admin' AND enabled=1",(actor,)).fetchone(),"administrator required",403)

class Store:
    def __init__(self,path):
        self.path=Path(path)
        parent=self.path.parent
        require(parent.is_dir() and not parent.is_symlink(),"private existing DB directory required")
        if os.name=="posix":
            require(parent.stat().st_mode & 0o077 == 0,"DB directory must be mode 0700")
        if self.path.exists() or self.path.is_symlink():
            require(not self.path.is_symlink() and self.path.is_file(),"invalid database path")
            if os.name=="posix":
                require(self.path.stat().st_mode & 0o077 == 0,"database must be private")
        else:
            fd=os.open(self.path,os.O_CREAT|os.O_EXCL|os.O_WRONLY,0o600)
            os.close(fd)
        with self.connect() as db:
            db.executescript(SCHEMA)
    @contextlib.contextmanager
    def connect(self):
        db=sqlite3.connect(self.path,timeout=5)
        db.row_factory=sqlite3.Row
        db.execute("PRAGMA foreign_keys=ON")
        try:
            yield db
            db.commit()
        except BaseException:
            db.rollback()
            raise
        finally:
            db.close()
    def add_user(self,actor,user,role,password):
        name(user)
        require(role in ("admin","viewer"),"invalid role")
        salt=secrets.token_bytes(32)
        hashed=password_hash(password,salt)
        with self.connect() as db:
            db.execute("BEGIN IMMEDIATE")
            if actor is None:
                require(not db.execute("SELECT 1 FROM accounts LIMIT 1").fetchone(),"already initialized",409)
                require(role=="admin","bootstrap administrator required")
            else:
                require_admin(db,actor)
            require(db.execute("SELECT COUNT(*) FROM accounts").fetchone()[0]<1000,"account limit",409)
            try:
                db.execute("INSERT INTO accounts(name,role,salt,password) VALUES(?,?,?,?)",(user,role,salt,hashed))
            except sqlite3.IntegrityError:
                raise Refused(409,"account exists")
            audit(db,actor or "bootstrap","account_created",user)
    def login(self,user,password):
        name(user)
        with self.connect() as db:
            row=db.execute("SELECT * FROM accounts WHERE name=?",(user,)).fetchone()
        salt=row["salt"] if row else b"\0"*32
        hashed=password_hash(password,salt)
        require(row and row["enabled"] and hmac.compare_digest(hashed,row["password"]),"invalid credentials",401)
        token=secrets.token_hex(32)
        now=int(time.time())
        with self.connect() as db:
            db.execute("BEGIN IMMEDIATE")
            db.execute("DELETE FROM sessions WHERE expiry<=?",(now,))
            require(db.execute("SELECT COUNT(*) FROM sessions WHERE account=?",(user,)).fetchone()[0]<8,"too many sessions",429)
            db.execute("INSERT INTO sessions VALUES(?,?,?)",(digest(token),user,now+SESSION_TTL))
            audit(db,user,"login",user)
        return {"token":token,"account":user,"role":row["role"],"expires_in":SESSION_TTL}
    def auth(self,token):
        require(isinstance(token,str) and HEX.fullmatch(token),"authentication required",401)
        with self.connect() as db:
            row=db.execute("SELECT a.name,a.role FROM sessions s JOIN accounts a ON a.name=s.account WHERE s.token=? AND s.expiry>? AND a.enabled=1",(digest(token),int(time.time()))).fetchone()
        require(row,"authentication required",401)
        return row["name"],row["role"]
    def logout(self,token):
        self.auth(token)
        with self.connect() as db:
            db.execute("DELETE FROM sessions WHERE token=?",(digest(token),))
    def disable_user(self,actor,value):
        keys(value,["name"])
        user=name(value["name"])
        require(user!=actor,"cannot disable current account")
        with self.connect() as db:
            db.execute("BEGIN IMMEDIATE")
            require_admin(db,actor)
            r=db.execute("UPDATE accounts SET enabled=0 WHERE name=? AND enabled=1",(user,))
            require(r.rowcount==1,"account not available",404)
            db.execute("DELETE FROM sessions WHERE account=?",(user,))
            audit(db,actor,"account_disabled",user)
    def add_node(self,actor,value):
        keys(value,["name","region","endpoint","server_id"])
        node=name(value["name"]); region=name(value["region"])
        url=endpoint(value["endpoint"]); sid=hexid(value["server_id"])
        token=secrets.token_hex(32)
        with self.connect() as db:
            db.execute("BEGIN IMMEDIATE")
            require_admin(db,actor)
            require(db.execute("SELECT COUNT(*) FROM nodes").fetchone()[0]<64,"node limit",409)
            try:
                db.execute("INSERT INTO nodes(name,region,endpoint,server_id,token) VALUES(?,?,?,?,?)",(node,region,url,sid,digest(token)))
            except sqlite3.IntegrityError:
                raise Refused(409,"node name, endpoint or server identity already exists")
            audit(db,actor,"node_created",node)
        return {"name":node,"node_token":token}
    def rotate_node(self,actor,value):
        keys(value,["name"])
        node=name(value["name"]); token=secrets.token_hex(32)
        with self.connect() as db:
            db.execute("BEGIN IMMEDIATE")
            require_admin(db,actor)
            r=db.execute("UPDATE nodes SET token=?,seen=NULL,metrics=NULL WHERE name=?",(digest(token),node))
            require(r.rowcount==1,"node missing",404)
            audit(db,actor,"node_token_rotated",node)
        return {"name":node,"node_token":token}
    def add_device(self,actor,value):
        keys(value,["id","public_key","label","owner","node"])
        device=hexid(value["id"]); key=hexid(value["public_key"])
        require(hashlib.sha256(bytes.fromhex(key)).hexdigest()==device,"device ID must match public key")
        title=label(value["label"]); owner=name(value["owner"]); node=name(value["node"])
        with self.connect() as db:
            db.execute("BEGIN IMMEDIATE")
            require_admin(db,actor)
            require(db.execute("SELECT 1 FROM accounts WHERE name=? AND enabled=1",(owner,)).fetchone(),"owner unavailable",404)
            require(db.execute("SELECT 1 FROM nodes WHERE name=?",(node,)).fetchone(),"node unavailable",404)
            require(db.execute("SELECT COUNT(*) FROM devices WHERE node=? AND enabled=1",(node,)).fetchone()[0]<4096,"node enrollment limit",409)
            try:
                db.execute("INSERT INTO devices VALUES(?,?,?,?,?,1,1)",(device,key,title,owner,node))
            except sqlite3.IntegrityError:
                raise Refused(409,"device already exists")
            audit(db,actor,"device_staged",device)
    def update_device(self,actor,value):
        keys(value,["id","revision","label","owner","node","enabled"])
        device=hexid(value["id"]); title=label(value["label"])
        owner=name(value["owner"]); node=name(value["node"])
        enabled=value["enabled"]; revision=value["revision"]
        require(type(enabled) is bool and type(revision) is int and revision>0,"invalid revision or state")
        with self.connect() as db:
            db.execute("BEGIN IMMEDIATE")
            require_admin(db,actor)
            require(db.execute("SELECT 1 FROM accounts WHERE name=? AND enabled=1",(owner,)).fetchone(),"owner unavailable",404)
            require(db.execute("SELECT 1 FROM nodes WHERE name=?",(node,)).fetchone(),"node unavailable",404)
            require(not enabled or db.execute("SELECT COUNT(*) FROM devices WHERE node=? AND enabled=1 AND id<>?",(node,device)).fetchone()[0]<4096,"node enrollment limit",409)
            r=db.execute("UPDATE devices SET label=?,owner=?,node=?,enabled=?,revision=revision+1 WHERE id=? AND revision=?",(title,owner,node,int(enabled),device,revision))
            require(r.rowcount==1,"device changed or missing; refresh",409)
            audit(db,actor,"device_updated_staged",device)
    def report(self,token,value):
        keys(value,["node","snapshot"])
        node=name(value["node"]); s=value["snapshot"]
        keys(s,["schema","capacity","occupied_slots","registered_connections","online_ids","pending_routes","approved_routes"])
        require(type(s["schema"]) is int and s["schema"]==1,"invalid snapshot schema")
        for field in ("capacity","occupied_slots","registered_connections","pending_routes","approved_routes"):
            require(type(s[field]) is int and 0<=s[field]<=128,"invalid metric")
        require(1<=s["capacity"]<=128 and s["occupied_slots"]<=s["capacity"] and s["registered_connections"]<=s["capacity"] and 2*(s["pending_routes"]+s["approved_routes"])<=s["registered_connections"],"inconsistent snapshot")
        ids=s["online_ids"]
        require(isinstance(ids,list) and len(ids)<=s["registered_connections"],"invalid online IDs")
        for item in ids:
            hexid(item)
        require(len(set(ids))==len(ids),"duplicate online ID")
        require(isinstance(token,str) and HEX.fullmatch(token),"node authentication required",401)
        with self.connect() as db:
            db.execute("BEGIN IMMEDIATE")
            row=db.execute("SELECT token FROM nodes WHERE name=?",(node,)).fetchone()
            require(row and hmac.compare_digest(row["token"],digest(token)),"node authentication required",401)
            known={r[0] for r in db.execute("SELECT id FROM devices WHERE node=? AND enabled=1",(node,))}
            filtered=sorted(set(ids)&known)
            s=dict(s,online_ids=filtered,unmapped_online=len(ids)-len(filtered))
            db.execute("UPDATE nodes SET seen=?,metrics=? WHERE name=?",(int(time.time()),json.dumps(s,separators=(",",":")),node))
    def dashboard(self,user,role):
        now=int(time.time())
        with self.connect() as db:
            nodes=[]
            online={}
            for row in db.execute("SELECT name,region,endpoint,server_id,seen,metrics FROM nodes ORDER BY name"):
                n=dict(row)
                metrics=json.loads(n.pop("metrics") or "null")
                fresh=bool(n["seen"] and 0<=now-n["seen"]<=REPORT_TTL and metrics is not None)
                n["state"]="reporting" if fresh else "stale" if n["seen"] else "unreported"
                if fresh:
                    online[n["name"]]=set(metrics.pop("online_ids"))
                    n["metrics"]=metrics
                else:
                    n["metrics"]=None
                nodes.append(n)
            sql="SELECT id,public_key,label,owner,node,enabled,revision FROM devices"
            rows=db.execute(sql+" ORDER BY id") if role=="admin" else db.execute(sql+" WHERE owner=? ORDER BY id",(user,))
            devices=[]
            for row in rows:
                d=dict(row)
                d["enabled"]=bool(d["enabled"])
                d["online"]=d["id"] in online[d["node"]] if d["node"] in online and d["enabled"] else None
                devices.append(d)
            accounts=[dict(r) for r in db.execute("SELECT name,role,enabled FROM accounts ORDER BY name")] if role=="admin" else []
            events=[dict(r) for r in db.execute("SELECT at,actor,action,target FROM audit ORDER BY id DESC LIMIT 100")] if role=="admin" else []
        return {"account":user,"role":role,"nodes":nodes,"devices":devices,"accounts":accounts,"audit":events,"routing":"independent_shards","configuration":"staged_restart_required"}
    def allowlist(self,node,actor):
        name(node)
        with self.connect() as db:
            db.execute("BEGIN IMMEDIATE")
            require_admin(db,actor)
            require(db.execute("SELECT 1 FROM nodes WHERE name=?",(node,)).fetchone(),"node missing",404)
            ids=[r[0] for r in db.execute("SELECT id FROM devices WHERE node=? AND enabled=1 ORDER BY id",(node,))]
            require(ids,"refuse empty allowlist; stop service instead",409)
            text="\n".join(ids)+"\n"
            audit(db,actor,"allowlist_exported",node)
            return {"node":node,"allowlist":text,"sha256":digest(text),"restart_required":True}

class Server(http.server.ThreadingHTTPServer):
    daemon_threads=True
    allow_reuse_address=True
    def __init__(self,address,store):
        self.store=store
        self.limit=threading.BoundedSemaphore(16)
        self.login_lock=threading.Lock()
        self.login_attempts=[]
        super().__init__(address,Handler)
        self.origin="http://127.0.0.1:"+str(self.server_port)
    def process_request(self,request,client_address):
        if not self.limit.acquire(False):
            self.shutdown_request(request)
            return
        request.settimeout(10)
        try:
            super().process_request(request,client_address)
        except BaseException:
            self.limit.release()
            raise
    def process_request_thread(self,request,client_address):
        try:
            super().process_request_thread(request,client_address)
        finally:
            self.limit.release()
    def login_limit(self):
        with self.login_lock:
            now=time.monotonic()
            self.login_attempts=[t for t in self.login_attempts if now-t<60]
            require(len(self.login_attempts)<12,"login rate limit",429)
            self.login_attempts.append(now)

class Handler(http.server.BaseHTTPRequestHandler):
    server_version="EXRemotePlatform/0.1"
    def log_message(self,*args):
        pass
    def response(self,status,body,kind="application/json; charset=utf-8"):
        data=json.dumps(body,ensure_ascii=False,separators=(",",":")).encode() if kind.startswith("application/json") else body
        self.send_response(status)
        self.send_header("Content-Type",kind)
        self.send_header("Content-Length",str(len(data)))
        self.send_header("Cache-Control","no-store")
        self.send_header("X-Content-Type-Options","nosniff")
        self.send_header("X-Frame-Options","DENY")
        self.send_header("Referrer-Policy","no-referrer")
        self.send_header("Content-Security-Policy","default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'")
        self.send_header("Connection","close")
        self.end_headers()
        self.wfile.write(data)
        self.close_connection=True
    def check_host(self):
        require(self.headers.get_all("Host")==[self.server.origin.removeprefix("http://")],"unreviewed host",403)
    def bearer(self):
        header=self.headers.get("Authorization","")
        require(header.startswith("Bearer ") and HEX.fullmatch(header[7:]),"authentication required",401)
        return header[7:]
    def read_json(self):
        require(self.headers.get_all("Content-Length") is not None and len(self.headers.get_all("Content-Length"))==1 and not self.headers.get("Transfer-Encoding"),"content length required")
        length=self.headers.get("Content-Length","")
        require(length.isascii() and length.isdigit() and len(length)<=5 and 1<=int(length)<=MAX_BODY,"invalid body size",413)
        require(self.headers.get_content_type()=="application/json","JSON required",415)
        def pairs(items):
            result={}
            for k,v in items:
                require(k not in result,"duplicate JSON field")
                result[k]=v
            return result
        try:
            data=json.loads(self.rfile.read(int(length)),object_pairs_hook=pairs)
        except (ValueError,UnicodeError,RecursionError):
            raise Refused(400,"invalid JSON")
        require(isinstance(data,dict),"JSON object required")
        return data
    def dispatch(self,post):
        self.check_host()
        if not post:
            assets={"/":("index.html","text/html; charset=utf-8"),"/app.js":("app.js","text/javascript; charset=utf-8"),"/style.css":("style.css","text/css; charset=utf-8")}
            if self.path in assets:
                file,kind=assets[self.path]
                return self.response(200,(ROOT/file).read_bytes(),kind)
            require(self.path=="/api/dashboard","not found",404)
            user,role=self.server.store.auth(self.bearer())
            return self.response(200,self.server.store.dashboard(user,role))
        data=self.read_json()
        store=self.server.store
        # Node reports are machine-to-machine only. Separate credentials cannot
        # access the human API, and browser-originated node requests are refused.
        if self.path=="/api/node/report":
            require(not self.headers.get("Origin"),"browser node report refused",403)
            store.report(self.bearer(),data)
            return self.response(200,{"ok":True})
        require(self.headers.get_all("Origin")==[self.server.origin],"unreviewed origin",403)
        if self.path=="/api/login":
            keys(data,["name","password"])
            self.server.login_limit()
            return self.response(200,store.login(data["name"],data["password"]))
        token=self.bearer()
        user,role=store.auth(token)
        if self.path=="/api/logout":
            keys(data,[])
            store.logout(token)
            return self.response(200,{"ok":True})
        require(role=="admin","administrator required",403)
        result={"ok":True}
        if self.path=="/api/account/create":
            keys(data,["name","role","password"])
            store.add_user(user,data["name"],data["role"],data["password"])
        elif self.path=="/api/account/disable":
            store.disable_user(user,data)
        elif self.path=="/api/node/create":
            result=store.add_node(user,data)
        elif self.path=="/api/node/rotate":
            result=store.rotate_node(user,data)
        elif self.path=="/api/device/create":
            store.add_device(user,data)
        elif self.path=="/api/device/update":
            store.update_device(user,data)
        elif self.path=="/api/allowlist/export":
            keys(data,["node"])
            result=store.allowlist(data["node"],user)
        else:
            raise Refused(404,"not found")
        self.response(200,result)
    def handle_request(self,post):
        try:
            self.dispatch(post)
        except Refused as e:
            self.response(e.status,{"error":str(e)})
        except (OSError,sqlite3.Error):
            self.response(503,{"error":"platform operation unavailable"})
    def do_GET(self):
        self.handle_request(False)
    def do_POST(self):
        self.handle_request(True)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db",required=True,type=Path)
    sub=parser.add_subparsers(dest="command",required=True)
    init=sub.add_parser("init"); init.add_argument("name")
    serve=sub.add_parser("serve"); serve.add_argument("--port",type=int,default=47823)
    args=parser.parse_args()
    os.umask(0o077)
    store=Store(args.db)
    if args.command=="init":
        password=getpass.getpass("Administrator password (12+ characters): ")
        require(password==getpass.getpass("Confirm password: "),"password mismatch")
        store.add_user(None,args.name,"admin",password)
        print("Initialized private platform database")
    else:
        require(1024<=args.port<=65535,"invalid port")
        with Server(("127.0.0.1",args.port),store) as server:
            print("EX Remote administration: "+server.origin,flush=True)
            server.serve_forever()
if __name__=="__main__":
    main()
