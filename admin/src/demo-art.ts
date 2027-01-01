// Made-up artwork for the demo hub's screens, drawn on the fly so no pictures are stored. Development only.
const TAU = Math.PI * 2;
type Draw = (g: CanvasRenderingContext2D, w: number, h: number) => void;
const ART: Record<string, Draw> = {
 tide(g,w,h){g.fillStyle='#ffd7c2';g.fillRect(0,0,w,h);const c=['#ff8a5c','#f4502a','#c81e4a','#7a1560','#2c1466','#120a3a'];c.forEach((k,i)=>{g.fillStyle=k;g.beginPath();g.moveTo(0,h);for(let x=0;x<=w;x+=3)g.lineTo(x,h*(.2+i*.135)+Math.sin(x/w*5+i*1.25)*h*.085+Math.sin(x/w*11+i*2)*h*.02);g.lineTo(w,h);g.fill();});},
 sun(g,w,h){const l=g.createLinearGradient(0,0,0,h);l.addColorStop(0,'#1b0f4f');l.addColorStop(.55,'#b3206e');l.addColorStop(1,'#ff7a3d');g.fillStyle=l;g.fillRect(0,0,w,h);const r=h*.36;for(let i=0;i<15;i++){const y=h*.55-r+i*(r*2/15);g.save();g.beginPath();g.rect(0,y,w,(r*2/15)*(1-i/17));g.clip();g.fillStyle='#ffe08a';g.beginPath();g.arc(w*.5,h*.55,r,0,TAU);g.fill();g.restore();}},
 rings(g,w,h){g.fillStyle='#f3efe6';g.fillRect(0,0,w,h);g.strokeStyle='#111';g.lineWidth=h*.02;for(const cx of [.34,.66])for(let r=h*.03;r<w;r+=h*.045){g.beginPath();g.arc(w*cx,h*.5,r,0,TAU);g.stroke();}g.globalCompositeOperation='multiply';g.fillStyle='#ff3b1f';g.beginPath();g.arc(w*.5,h*.5,h*.3,0,TAU);g.fill();g.globalCompositeOperation='source-over';},
 fold(g,w,h){const c=['#00b38f','#06463f','#9df0c6','#0a7a66'];const n=9;for(let i=0;i<n;i++){const x=i*w/n,x2=x+w/n;const l=g.createLinearGradient(x,0,x2,0);l.addColorStop(0,c[i%4]);l.addColorStop(1,c[(i+1)%4]);g.fillStyle=l;g.beginPath();const a=i%2?h*.16:0,b=i%2?0:h*.16;g.moveTo(x,-h*.2+a);g.lineTo(x2+1,-h*.2+b);g.lineTo(x2+1,h*1.2);g.lineTo(x,h*1.2);g.fill();}},
 slow(g,w,h){g.fillStyle='#ffb3d9';g.fillRect(0,0,w,h);g.fillStyle='#0b5d2e';g.font=`900 ${h*1.05}px "Schibsted Grotesk"`;g.textBaseline='middle';const k=w*.94/g.measureText('slow').width;g.save();g.translate(w*.02,h*.47);g.scale(k,Math.max(k,.9));g.fillText('slow',0,0);g.restore();},
 drift(g,w,h){g.fillStyle='#1a1de0';g.fillRect(0,0,w,h);for(const [x,y,r,c] of ([[.2,.3,.9,'#00d0ff'],[.8,.15,.8,'#7a2cff'],[.75,.95,1,'#ff5fa8'],[.15,1,.7,'#fff3a8'],[.5,.55,.5,'#ffffff']] as [number,number,number,string][])){const q=g.createRadialGradient(x*w,y*h,0,x*w,y*h,r*h);q.addColorStop(0,c);q.addColorStop(1,c+'00');g.fillStyle=q;g.fillRect(0,0,w,h);}},
 cut(g,w,h){g.fillStyle='#e9ff3d';g.fillRect(0,0,w,h);g.fillStyle='#101010';const n=14;for(let i=0;i<n;i++){const t=i/n;g.beginPath();g.moveTo(w*t,0);g.lineTo(w*(t+.045*(1-t)+.006),0);g.lineTo(w*(1-t)*.9+w*.08,h);g.lineTo(w*(1-t)*.9+w*.045,h);g.fill();}},
 moon(g,w,h){g.fillStyle='#0c0c10';g.fillRect(0,0,w,h);for(let i=0;i<7;i++){const x=w*(.1+i*.133),r=h*.15;g.fillStyle='#f2f0ea';g.beginPath();g.arc(x,h*.5,r,0,TAU);g.fill();g.fillStyle='#0c0c10';g.beginPath();g.arc(x+(i-3)*r*.62,h*.5,i===3?0:r*1.01,0,TAU);g.fill();}},
};
const made = new Map<string, Promise<Blob>>();
export function art(name: string, w = 1280, h = 720): Promise<Blob> {
  const key = `${name} ${w} ${h}`;
  let blob = made.get(key);
  if (!blob) {
    blob = document.fonts.load('900 40px "Schibsted Grotesk"').then(() => new Promise<Blob>((done) => {
      const c = Object.assign(document.createElement("canvas"), { width: w, height: h });
      (ART[name] ?? ART.drift)(c.getContext("2d")!, w, h);
      c.toBlob((b) => done(b!), "image/jpeg", 0.92);
    }));
    made.set(key, blob);
  }
  return blob;
}
