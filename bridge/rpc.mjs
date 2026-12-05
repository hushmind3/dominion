import {spawn} from 'node:child_process'
import {createInterface} from 'node:readline'
import {EventEmitter} from 'node:events'

export class AppServer extends EventEmitter {
  constructor(command,args,options={}) {
    super()
    this.next=0
    this.pending=new Map()
    this.child=spawn(command,args,{...options,stdio:['pipe','pipe','inherit'],windowsHide:true})
    this.child.stdin.on('error',e=>this.fail(e))
    this.child.on('error',e=>this.fail(e))
    this.child.on('exit',(code,signal)=>this.fail(new Error('Codex App Server exited: '+(code??signal))))
    this.lines=createInterface({input:this.child.stdout})
    this.lines.on('line',line=>{
      let m
      try{m=JSON.parse(line)}catch{this.fail(new Error('Invalid Codex JSON-RPC frame'));return}
      if(m.method){this.emit(m.id===undefined?'notification':'request',m);return}
      const p=this.pending.get(m.id);if(!p)return
      this.pending.delete(m.id);clearTimeout(p.timer)
      m.error?p.reject(new Error(m.error.message??'Codex RPC failed')):p.resolve(m.result)
    })
  }
  fail(error){if(this.failure)return;this.failure=error
    for(const p of this.pending.values()){clearTimeout(p.timer);p.reject(error)}
    this.pending.clear();this.emit('closed',error)
  }
  write(message){if(this.failure)throw this.failure;this.child.stdin.write(JSON.stringify(message)+'\n')}
  call(method,params={},timeout=60000){
    if(this.failure)return Promise.reject(this.failure)
    const id=++this.next
    return new Promise((resolve,reject)=>{
      const timer=setTimeout(()=>{this.pending.delete(id);reject(new Error('Codex RPC timed out: '+method))},timeout)
      this.pending.set(id,{resolve,reject,timer})
      try{this.write({id,method,params})}catch(e){clearTimeout(timer);this.pending.delete(id);reject(e)}
    })
  }
  async initialize(){
    const result=await this.call('initialize',{clientInfo:{name:'dominion',title:'DOMINION',version:'0.4.4'},capabilities:{experimentalApi:true,requestAttestation:false}})
    this.write({method:'initialized'})
    return result
  }
  reply(id,result){this.write({id,result})}
  reject(id,message){this.write({id,error:{code:-32601,message}})}
  close(){this.child.kill()}
}
