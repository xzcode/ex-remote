#!/usr/bin/env python3
"""Report only fresh, local signaling snapshots through an operator SSH tunnel."""
import argparse
import json
import os
import re
import stat
import time
import urllib.request
from pathlib import Path
from urllib.parse import urlsplit

def read_private(path,limit):
    fd=os.open(path,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
    with os.fdopen(fd,"rb") as stream:
        meta=os.fstat(stream.fileno())
        if not stat.S_ISREG(meta.st_mode) or meta.st_mode & 0o077 or meta.st_size>limit:
            raise ValueError("private bounded regular file required")
        data=stream.read(limit+1)
        if len(data)>limit:
            raise ValueError("file too large")
        return data,meta.st_mtime

class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self,*args,**kwargs):
        return None

def report(endpoint,node,token_path,snapshot):
    p=urlsplit(endpoint)
    if p.scheme!="http" or p.hostname!="127.0.0.1" or not p.port or p.netloc!="127.0.0.1:"+str(p.port) or p.path or p.query or p.fragment:
        raise ValueError("use exact http://127.0.0.1:PORT through a trusted SSH tunnel")
    token,_=read_private(token_path,128)
    token=token.decode("ascii").strip()
    if not re.fullmatch(r"[0-9a-f]{64}",token):
        raise ValueError("invalid node token")
    data,mtime=read_private(snapshot,32768)
    if not 0<=time.time()-mtime<=15:
        raise ValueError("stale signaling snapshot")
    body=json.dumps({"node":node,"snapshot":json.loads(data)},separators=(",",":")).encode()
    request=urllib.request.Request(endpoint+"/api/node/report",body,headers={"Content-Type":"application/json","Authorization":"Bearer "+token},method="POST")
    opener=urllib.request.build_opener(urllib.request.ProxyHandler({}),NoRedirect())
    with opener.open(request,timeout=5) as response:
        if response.status!=200:
            raise ValueError("report refused")
        response.read(1024)

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--endpoint",default="http://127.0.0.1:47823")
    p.add_argument("--node",required=True)
    p.add_argument("--token-file",required=True,type=Path)
    p.add_argument("--snapshot",required=True,type=Path)
    p.add_argument("--once",action="store_true")
    args=p.parse_args()
    while True:
        try:
            report(args.endpoint,args.node,args.token_file,args.snapshot)
            if args.once:
                print("snapshot accepted")
                return
        except (OSError,ValueError):
            print("snapshot unavailable or report refused",flush=True)
            if args.once:
                raise SystemExit(1)
        time.sleep(5)

if __name__=="__main__":
    main()
