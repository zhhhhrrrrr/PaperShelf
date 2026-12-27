const fs=require("fs"),{chromium}=require("playwright-core");
(async()=>{
const browser=await chromium.launch({channel:"msedge",headless:true});
try{
const p=await browser.newPage();
await p.route("http://local.test/**",r=>{
 const f=new URL(r.request().url()).pathname.slice(1);
 if(!f)return r.fulfill({contentType:"text/html",body:"<body></body>"});
 if(f.includes("/")||f.includes(".."))return r.abort();
 return r.fulfill({path:"../PaperShelf-App/reader/"+f,contentType:f.endsWith(".mjs")?"application/javascript":"application/octet-stream"})
});
await p.goto("http://local.test/");
for(const name of process.argv.slice(2)){
 console.log(name,await p.evaluate(async data=>{
 const api=await import('/pdf.min.mjs');api.GlobalWorkerOptions.workerSrc='/pdf.worker.min.mjs';
 const pdf=await api.getDocument({data:Uint8Array.from(atob(data),c=>c.charCodeAt(0)),cMapUrl:location.href,cMapPacked:true,standardFontDataUrl:location.href,isEvalSupported:false}).promise;
 const results=[];
 for(const width of [1050,1400,1700,1950]){
 const t=performance.now(),pg=await pdf.getPage(1),s=pg.getViewport({scale:1}),w=Math.floor(Math.min(width,Math.sqrt(4200000*s.width/s.height))),view=pg.getViewport({scale:w/s.width});
 const c=document.createElement('canvas');c.width=w;c.height=Math.round(view.height);
 await pg.render({canvasContext:c.getContext('2d'),viewport:view}).promise;
 const text=await pg.getTextContent();await pg.getAnnotations();
 results.push([w,c.height,Math.round(performance.now()-t)])
 }
 await pdf.destroy();return results
 },fs.readFileSync(name,"base64")))
}
}finally{await browser.close()}
})()
