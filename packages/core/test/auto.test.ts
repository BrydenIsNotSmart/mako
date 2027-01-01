import assert from 'node:assert/strict';
import {test} from 'node:test';
/** The server and the player are stand-ins here, so they have no types. */
import {Automatic,AUTO,type Memory} from '../src/auto.ts';
import {Playback} from '../src/playback.ts';
import {ApiError} from '../src/api.ts';
const real=Date.now, c={height:2160,original:16000,bandwidth:6000,slow:false,local:false};
function setup(memory?: Memory) {
 let t=0;const a=new Automatic(()=>t,memory),check=(at: number,x={},on=true)=>{t=at;return a.check({...c,...x},on)},wait=(at: number,len: number,x={})=>{t=at;a.waiting();return check(at+len,x)};
 return {a,wait,check};
}
test('Long stall at 2s even when ongoing and no start/seek/pause waits',()=>{
 const {a,check,wait}=setup();assert.equal(wait(2500,3000),undefined);a.reset();assert.equal(wait(6000,2500),undefined);
 check(10000);a.waiting();assert.equal(check(11999,{},false),undefined);assert.equal(check(12000,{},false),720);
});
test('Pairs, local and slow server',()=>{
 for (const [x,dt,expected] of [[{},60000,720],[{},60001,undefined],[{local:true},1000,undefined],[{slow:true},1000,undefined]] as [object,number,number | undefined][]) {
 const {wait}=setup(); assert.equal(wait(5000,500,x),undefined);assert.equal(wait(5000+dt,500,x),expected);}
 assert.equal(setup().wait(4000,2000,{slow:true}),undefined);assert.equal(setup().wait(4000,2000,{local:true}),720);
});
test('At home the fourth short wait within a minute counts',()=>{
 const run=(gap: number)=>{const {wait}=setup();return [0,1,2,3].map((n)=>wait(5000+n*gap,500,{local:true}))};
 assert.deepEqual(run(5000),[undefined,undefined,undefined,720]);assert.deepEqual(run(20001),[undefined,undefined,undefined,undefined]);
});
test('75%, avoid no-op, 480 floor and cooldown',()=>{
 for(const [bw,expect] of [[11000,1080],[5334,720],[5333,480],[800,480]])assert.equal(setup().wait(5000,2000,{bandwidth:bw}),expect);
 assert.equal(setup().wait(5000,2000,{height:1080,bandwidth:50000}),720);
 const {wait,a}=setup();a.applied(720);assert.equal(wait(17000,2000),undefined);assert.equal(wait(18000,2000),480);a.applied(480);assert.equal(wait(60000,2000),undefined);
});
test('3 minutes calm, 5 minute hold, 1.6 margin',()=>{
 const {check,wait,a}=setup(); a.applied(480);assert.equal(check(299999,{bandwidth:6400}),undefined);assert.equal(check(300000,{bandwidth:6399}),undefined);assert.equal(check(300000,{bandwidth:6400}),720);a.applied(720);assert.equal(check(479999,{bandwidth:12800}),undefined);assert.equal(check(480000,{bandwidth:12800}),1080);
});
test('Failed upgrade blocks that tier and doubles calm for remaining tiers',()=>{
 const {check,wait,a}=setup();a.applied(720);check(300000);a.applied(1080);assert.equal(wait(330000,2000,{bandwidth:1000}),480);a.applied(480);
 assert.equal(check(691999,{bandwidth:20000}),undefined);assert.equal(check(692000,{bandwidth:20000}),720);a.applied(720);assert.equal(check(2000000,{bandwidth:20000}),undefined);
});
test('What is remembered for the next title goes up again too',()=>{
 const {a,check}=setup();assert.deepEqual(a.applied(1080),{at:0,quality:1080,lower:true});check(300000);const {lower,...memory}=a.applied(0);
 assert.equal(lower,false);assert.equal(new Automatic(()=>300001,memory).quality,0);assert.equal(new Automatic(()=>300001,{at:300000,quality:720}).quality,720);
});
test('10 min failure expiry, memory expires after one day',()=>{
 const {check,wait,a}=setup();a.applied(1080);wait(600000,2000);a.applied(720);assert.equal(check(902000,{bandwidth:20000}),1080);
 for(const age of [0,86399999,86400000])assert.equal(setup({at:-age,quality:720}).a.quality,age===86400000?0:720);
});
test('No room stops requests',()=>{const {a,wait}=setup();a.noRoom();assert.equal(wait(5000,2000),undefined);assert.equal(wait(85000,2500),undefined)});
const turn=()=>new Promise(r=>setTimeout(r,5));
async function rig(q?: number,mode='direct'){
 const sent: any[]=[],gone: string[]=[],prefs=new Map(),engine: any={load(){},stop(){},rate(){},play(){},stats:()=>({bandwidth:6000}),prepare:async()=>()=>3};
 if(q!==undefined)prefs.set('quality',q);
 const api: any={base:'server',url:(x: string)=>x,delete:async (x: string)=>{gone.push(x)},post:async()=>({}),play:async (b: any)=>{sent.push(b);return {id:String(sent.length),url:'/x',overlap:true,mode,height:2160,kbps:18000,local:false,offset:0,start:b.start??0,subs:[],audio:[],duration:5000,markers:[]}}};
 const p: any=new Playback(api,{} as any, {get:(k: string,d: any)=>prefs.get(k)??d,set:(k: string,v: unknown)=>void prefs.set(k,v)});p.engine=engine;await p.open({kind:'movie',id:5});p.playing();return {sent,gone,api,engine,p,prefs};
}
test('Saved quality including Original and missing key',async()=>{
 for(const q of [0,720,undefined]){let t=0;Date.now=()=>t;const {p,sent,prefs}=await rig(q);try{assert.equal(p.state.quality,q??AUTO);assert.equal(sent[0].quality,q??0);t=5000;p.waiting();t=7000;p.playing();await turn();assert.equal(sent.length,q===undefined?2:1);if(q===undefined){assert.equal(sent[1].quality,720);assert.equal(prefs.get('auto.server').quality,720);assert.equal(p.choices[0].label,'Automatic · 720p');}}finally{Date.now=real;await p.close()}}
});
test('No room keeps the playing stream and never retries',async()=>{
 let t=0;Date.now=()=>t;const {p,api,gone}=await rig();let n=0;api.play=async()=>{n++;throw new ApiError('busy',429)};
 try{for(let j=1;j<=2;j++){t+=30000;p.waiting();t+=2000;p.playing();await turn()}assert.equal(n,1);assert.equal(p.state.session.id,'1');assert.equal(gone.length,0);assert.equal(p.quality,0)}finally{Date.now=real;await p.close()}
});
test('Rapid picks clean up POST in flight and last choice wins',async()=>{
 const {p,api,sent,gone}=await rig();const play=api.play;let resume: any;api.play=async (b: any)=>{if(b.quality===1080)await new Promise(r=>resume=r);return play(b)};
 try{p.setQuality(1080);await turn();p.setQuality(720);p.setQuality(480);resume();await turn();assert.deepEqual(sent.map(x=>x.quality),[0,1080,480]);assert.equal(p.state.session.id,'3');assert.deepEqual(gone.sort(),['/play/1','/play/2'])}finally{await p.close()}
});
test('Overlap denied stops first and reopens',async()=>{
 const {p,api,sent,gone}=await rig();const play=api.play;api.play=async (b: any)=>{if(b.overlap)throw new ApiError('stop first',409);assert.deepEqual(gone,['/play/1']);return play(b)};
 try{p.setQuality(720);await turn();assert.equal(p.state.session.id,'2');assert.equal(sent.at(-1).quality,720)}finally{await p.close()}
});
test('Failed warm-up ends both streams before ordinary startup',async()=>{
 const {p,engine,gone}=await rig();engine.prepare=async()=>{throw Error()};
 try{p.setQuality(720);await turn();assert.equal(p.state.session.id,'3');assert.deepEqual(gone.sort(),['/play/1','/play/2'])}finally{await p.close()}
});
test('Hidden player and slow transcode do not lower',async()=>{
 let t=0;Date.now=()=>t;
 for(const mode of ['direct','transcode']){const {p,sent}=await rig(undefined,mode);try{(globalThis as any).document={hidden:mode==='direct'};t+=5000;p.waiting();t+=3000;p.playing();await turn();assert.equal(sent.length,1)}finally{await p.close();delete (globalThis as any).document}}
 Date.now=real;
});
test('Switching addresses separates memory, live and Watch together keep Original',async()=>{
 const {p,api,prefs,sent}=await rig();try{prefs.set('auto.server',{quality:720,at:real()});await p.open({kind:'movie',id:6});assert.equal(sent.at(-1).quality,720);
 api.base='other';await p.open({kind:'movie',id:6});assert.equal(sent.at(-1).quality,0);api.base='server';await p.open({kind:'channel',id:'q'});assert.equal(sent.at(-1).quality,0);p.party=()=>{};await p.open({kind:'movie',id:6});assert.equal(sent.at(-1).quality,0)}finally{await p.close()}
});
test('An abandoned warm-up cannot replace a fixed choice',async()=>{
 const {p,engine,sent,gone}=await rig();let resume: any;engine.prepare=async()=>new Promise(r=>resume=()=>r(()=>3));
 try{p.setQuality(720);await turn();engine.prepare=async()=>()=>5;p.setQuality(0);resume();await turn();assert.deepEqual(sent.map(x=>x.quality),[0,720,0]);assert.equal(p.quality,0);assert.deepEqual(gone.sort(),['/play/1','/play/2'])}finally{await p.close()}
});
