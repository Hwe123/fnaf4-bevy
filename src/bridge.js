// Minimal host surface for the supplied Clickteam interpreter. No browser or network.
const window = globalThis, top = window;
let lag=0,clock=0, pending=[], serial=0, audio=[], draw=[], dirty=false;
const OriginalDate=Date;
globalThis.Date=class extends OriginalDate {
  constructor(...v){super(...(v.length?v:[clock+1000000]))}
  static now(){return clock+1000000}
};
function schedule(f,ms=0){pending.push([clock+ms-Math.min(ms,lag),f]);return pending.length}
window.setTimeout=schedule;
window.innerWidth=1024;window.innerHeight=768;
window.focus=()=>{};window.location={href:"file:///game/",protocol:"file:"};
window.navigator={platform:"Linux",userAgent:"Firefox",appVersion:"5.0",vendor:""};
const nameOf=p=>decodeURIComponent(p.split("/").pop().split("?")[0]);
const localStorage={getItem:k=>saved[k]||null,setItem(k,v){saved[k]=String(v);dirty=true}};
class Events{
 constructor(){this.events={}}
 addEventListener(k,f){(this.events[k]??=[]).push(f)}
 removeEventListener(k,f){this.events[k]=(this.events[k]||[]).filter(o=>o!==f)}
 sendEvent(k,e){for(const f of this.events[k]||[]) f.call(this,e)}
}
const keys=new Events();
window.addEventListener=keys.addEventListener.bind(keys);
window.removeEventListener=keys.removeEventListener.bind(keys);
class XMLHttpRequest extends Events{
 open(_,url){this.path=nameOf(url)}
 overrideMimeType(){}
 send(){schedule(()=>{this.status=200;this.readyState=4;this.responseText=fileData(this.path);this.onload()})}
}
window.XMLHttpRequest=XMLHttpRequest;
class Image extends Events{
 set src(p){this.id=nameOf(p);const size=meta[this.id];[this.width,this.height]=size||[1,1];this.complete=true;
 schedule(()=>{if(size)this.onload?.();else this.onerror?.()})}
 get src(){return this.id}
}
class Audio extends Events{
 constructor(){super();this.volume=1;this.playbackRate=1;this.start=0;this.paused=true;this.offset=0}
 canPlayType(t){return t==='audio/ogg'?'probably':''}
 load(){this.id=nameOf(this.src);this.duration=meta[this.id]||0.1;schedule(()=>this.sendEvent('loadeddata',{}))}
 get volume(){return this._vol}
 set volume(v){if(this._vol===v)return;this._vol=v;if(this.id&&!this.paused)audio.push([this.id,-2,v])}
 get currentTime(){return this.paused?this.offset:this.offset+(clock-this.start)*this.playbackRate/1000}
 set currentTime(v){this.offset=v;this.start=clock}
 get ended(){return this.currentTime>=this.duration}
 play(){this.start=clock;this.paused=false;audio.push([this.id,this.volume,this.playbackRate,this.offset]);return Promise.resolve()}
 pause(){this.offset=this.currentTime;this.paused=true;audio.push([this.id,-1])}
}
class HTMLElement extends Events{
 constructor(){super();this.style={};this.offsetLeft=this.offsetTop=this.scrollLeft=this.scrollTop=0}
 appendChild(c){c.parentElement=this}
 removeChild(){}
 setAttribute(){}
 focus(){}
}
const layers = typeof FinalizationRegistry==="function"?new FinalizationRegistry(id=>draw.push([id,"drop"])):null;
class Surface extends HTMLElement{
 constructor(){super();this.id=serial++;if(this.id)layers?.register(this,this.id);this.width=1024;this.height=768}
 getContext(){if(!this.ctx){draw.push([this.id,"init",this.width,this.height]);this.ctx=new Painter(this)}return this.ctx}
}
class Painter{
 constructor(c){this.canvas=c;this.stack=[];this.tx=0;this.ty=0;this.complex=false;this.globalAlpha=1;this.fillStyle="#000000";this.font="14px sans";this.globalCompositeOperation="source-over"}
 op(...args){draw.push([this.canvas.id,...args])}
 save(){this.stack.push([this.tx,this.ty,this.complex,this.globalAlpha,this.fillStyle,this.font,this.globalCompositeOperation]);this.op("save")}
 restore(){if(this.stack.length){[this.tx,this.ty,this.complex,this.globalAlpha,this.fillStyle,this.font,this.globalCompositeOperation]=this.stack.pop();this.op("restore")}}
 drawImage(i,...a){if(!i)return;if(a.length===2)a.push(i.width,i.height);if(a.length===4)a.unshift(0,0,i.width,i.height);if(this.canvas.id===0&&!this.complex) {
   let left=a[4]+this.tx,top=a[5]+this.ty;
   if(left>=1024||top>=768||left+a[6]<=0||top+a[7]<=0)return;
  }
  this.op("img",i.id,...a,this.globalAlpha,this.globalCompositeOperation)}
 fillRect(...a){this.op("fill",...a,this.fillStyle,this.globalAlpha)}
 fillText(t,x,y){this.op("text",String(t),x,y,this.font,this.fillStyle,this.globalAlpha)}
 measureText(t){return {width:measure(this.font,String(t))}}
 getImageData(x,y,w,h){const bytes=readPixels(JSON.stringify(draw),this.canvas.id,x,y,w,h);draw=[];return {data:new Uint8ClampedArray(bytes),width:w,height:h}}
 putImageData(v,x,y){this.op("put",x,y,v.width,v.height,Array.from(v.data))}
 createPattern(i){return {tile:i.id}}
 createLinearGradient(){return {addColorStop(){}}}
}
for(const k of ["translate","rotate","scale","transform","setTransform","clearRect","beginPath","closePath","rect","moveTo","lineTo","clip","stroke","fill","arc","strokeRect"])
 Painter.prototype[k]=function(...a){
   if(k==='translate'){this.tx+=a[0];this.ty+=a[1]}
   else if(k==='scale'&&(a[0]!==1||a[1]!==1)||k==='rotate'||k.endsWith('ransform'))this.complex=true;
   this.op(k,...a)
 };
const screenCanvas=new Surface(),document=new HTMLElement();
document.body=document.documentElement=document.head=new HTMLElement();
document.body.appendChild(screenCanvas);
document.getElementById=()=>screenCanvas;
document.createElement=t=>t==='canvas'?new Surface():new HTMLElement();
document.getElementsByTagName=()=>[document.head];
window.document=document;
function frame(dt,events){
 clock+=dt;
 for(const [kind,x,y,b] of events){
 const e={type:kind,preventDefault(){},stopPropagation(){},keyCode:x,which:kind.startsWith("mouse")?b+1:x,charCode:x,pageX:x,pageY:y,clientX:x,clientY:y,button:b,target:screenCanvas};
 keys.sendEvent(kind,e);screenCanvas.sendEvent(kind,e);document.sendEvent(kind,e)
 }
 const queue=pending;pending=[];
 for(const [at,fn] of queue){if(at<=clock+0.1){lag=Math.min(dt,clock-at);fn();lag=0;}else pending.push([at,fn])}
 const out=JSON.stringify([draw,audio,dirty?saved:null,pending.length===0,window.gameRuntime?.Pc?.we??-1]);dirty=false;draw=[];audio=[];return out
}
function frameJson(dt, raw) { return frame(dt, raw ? JSON.parse(raw) : []); }
document.head.src="Runtime.js";
