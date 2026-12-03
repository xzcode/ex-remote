import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { createHash } from 'node:crypto';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createRequire } from 'node:module';
const require=createRequire(import.meta.url);
const {chromium}=require(process.env.EX_REMOTE_PLAYWRIGHT_MODULE||'playwright');
const dir=await mkdtemp(join(tmpdir(),'ex-remote-platform-browser-'));
const root=resolve(import.meta.dirname,'../../servers/platform');
const password='isolated-fixture-password';
const child=spawn('python3',['-u','-c',
 'import sys; from pathlib import Path; from platform_server import Store,Server; db=Store(Path(sys.argv[1])); db.add_user(None,"admin","admin","isolated-fixture-password"); s=Server(("127.0.0.1",0),db); print(s.origin,flush=True); s.serve_forever()',
 join(dir,'db.sqlite3')],{cwd:root,stdio:['ignore','pipe','inherit']});
let browser;
try{
 const origin=await new Promise((ok,fail)=>{
   const timer=setTimeout(()=>fail(Error('fixture startup timeout')),10000);
   child.once('exit',code=>{clearTimeout(timer);fail(Error('fixture exited '+code));});
   child.stdout.once('data',data=>{clearTimeout(timer);ok(data.toString().trim());});
 });
 assert.match(origin,/^http:\/\/127\.0\.0\.1:\d+$/);
 browser=await chromium.launch({headless:true});
 const page=await browser.newPage({acceptDownloads:true});
 const errors=[];page.on('pageerror',e=>errors.push(e.message));
 await page.goto(origin);
 await page.locator('#sign-in [name=name]').fill('admin');
 await page.locator('#sign-in [name=password]').fill(password);
 await page.locator('#sign-in button').click();
 await page.locator('#workspace').waitFor({state:'visible'});
 const form=page.locator('#node-create');
 for(const [k,v] of Object.entries({name:'tokyo',region:'jp',endpoint:'wss://tokyo.example.invalid/v1/ws',server_id:'1'.repeat(64)}))await form.locator('[name='+k+']').fill(v);
 await form.locator('button').click();
 await page.locator('#nodes tbody tr').filter({hasText:'tokyo'}).waitFor();
 assert.match(await page.locator('#node-secret').textContent(),/[0-9a-f]{64}/);
 await page.locator('#hide-token').click();
 assert.equal(await page.locator('#node-secret').textContent(),'');
 const user=page.locator('#account-create');
 await user.locator('[name=name]').fill('viewer');await user.locator('[name=role]').selectOption('viewer');
 await user.locator('[name=password]').fill(password);await user.locator('button').click();
 await page.locator('#accounts tbody tr').filter({hasText:'viewer'}).waitFor();
 const key=Buffer.alloc(32,9),id=createHash('sha256').update(key).digest('hex');
 const device=page.locator('#device-create');
 for(const [k,v] of Object.entries({id,public_key:key.toString('hex'),label:'Fixture Laptop'}))await device.locator('[name='+k+']').fill(v);
 await device.locator('[name=owner]').selectOption('viewer');await device.locator('[name=node]').selectOption('tokyo');
 await device.locator('button').click();await page.locator('#devices tbody tr').filter({hasText:'Fixture Laptop'}).waitFor();
 await page.locator('#devices').getByRole('button',{name:'Edit',exact:true}).click();
 await page.locator('#device-edit [name=label]').fill('Edited Laptop');
 await page.locator('#device-edit').getByRole('button',{name:'Save staged change'}).click();
 await page.locator('#devices tbody tr').filter({hasText:'Edited Laptop'}).waitFor();
 const dl=page.waitForEvent('download');await page.getByRole('button',{name:'Export allowlist'}).click();
 const download=await dl;assert.equal(await readFile(await download.path(),'utf8'),id+'\n');
 await page.locator('#logout').click();await page.locator('#login').waitFor({state:'visible'});
 await page.locator('#sign-in [name=name]').fill('viewer');await page.locator('#sign-in [name=password]').fill(password);
 await page.locator('#sign-in button').click();await page.locator('#workspace').waitFor({state:'visible'});
 await page.locator('#devices tbody tr').filter({hasText:'Edited Laptop'}).waitFor();
 assert.equal(await page.locator('#account-panel').isVisible(),false);
 assert.equal(await page.getByRole('button',{name:'Export allowlist'}).count(),0);
 assert.equal(await page.locator('#device-create').isVisible(),false);
 assert.deepEqual(errors,[]);
 console.log('PASS actual Chromium login, node token, account, device edit, allowlist download, owner-scoped viewer and browser security');
}finally{
 if(browser)await browser.close();
 child.kill('SIGTERM');
 if(child.exitCode===null)await once(child,'exit').catch(()=>{});
 await rm(dir,{recursive:true,force:true});
}
