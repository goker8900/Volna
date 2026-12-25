const {chromium}=require('playwright-core'),fs=require('fs')
async function search(){
 const root=process.env.HOME+'/.cache/ms-playwright/'
 const exe=process.platform==='win32'?undefined:fs.readdirSync(root).filter(x=>x.startsWith('chromium_headless_shell-')).sort().reverse().map(x=>root+x+'/chrome-headless-shell-linux64/chrome-headless-shell').find(x=>fs.existsSync(x))
 const b=process.platform==='win32'&&fs.existsSync('loaders.cache')?await chromium.launch({channel:'msedge'}).catch(()=>chromium.launch({channel:'chrome'})):await chromium.launch({executablePath:exe})
 try{
 const p=await b.newPage()
 await p.route('**/*',r=>['image','media','font'].includes(r.request().resourceType())?r.abort():r.continue())
 await p.goto('https://open.spotify.com/search/'+encodeURIComponent(process.argv[2])+'/tracks',{waitUntil:'domcontentloaded',timeout:30000})
 const rows=p.locator('[role=row] a[href^="/track/"]')
 await rows.first().waitFor({timeout:18000})
 console.log(JSON.stringify(await rows.evaluateAll(links=>links.map(a=>{
 const row=a.closest('[role=row]'),time=row.innerText.trim().split('\n').pop().split(':').reduce((n,x)=>n*60+Number(x),0)
 return [a.innerText,Array.from(row.querySelectorAll('a[href^="/artist/"]'),x=>x.innerText),a.getAttribute('href').split('/')[2],time*1000,row.querySelector('img')?.src]
 }))))
 }finally{await b.close()}
}
search().catch(()=>process.exitCode=1)
