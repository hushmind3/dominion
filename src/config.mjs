import { resolve } from "node:path";
const VALID_ID=/^[a-zA-Z0-9_-]{1,64}$/;
export function sessionName(value){
  if(typeof value!=="string"||!VALID_ID.test(value))throw new TypeError("Invalid session ID");
  return value;
}
export function requestText(value){
  if(typeof value!=="string"||!value.trim()||value.length>64000)throw new TypeError("Message must contain 1–64000 characters");
  return value.trim();
}
export function readConfig(env=process.env,cwd=process.cwd()){
  const host=env.DOMINION_HOST??"127.0.0.1";
  if(!["localhost","127.0.0.1","::1"].includes(host))throw Error("DOMINION_HOST must bind to loopback");
  const port=Number(env.DOMINION_PORT??4322);
  if(!Number.isInteger(port)||port<1||port>65535)throw Error("Invalid DOMINION_PORT");
  return Object.freeze({host,port,workspace:resolve(cwd,env.DOMINION_WORKSPACE??"."),
    sessionDir:resolve(cwd,env.DOMINION_DATA??".data","pi-sessions"),
    enableActions:env.DOMINION_ENABLE_ACTIONS==="1"});
}
