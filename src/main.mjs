import { readConfig } from "./config.mjs";
import { createPiBridge } from "./engine.mjs";
import { makeHttpServer } from "./http.mjs";
const config={...readConfig(),sharedUi:process.argv.includes("--shared-ui")},pi=createPiBridge(config),server=makeHttpServer(pi,config);
server.listen(config.port,config.host,()=>console.log(
  "DOMINION stock Pi Coding Agent 1.7.0 http://"+config.host+":"+config.port));
let closing=false;
async function stop(){
  if(closing)return;closing=true;server.close();await pi.close();process.exit(0);
}
process.on("SIGTERM",()=>void stop());process.on("SIGINT",()=>void stop());
