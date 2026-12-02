import { readConfig } from "./config.mjs";
import { createPiEngine } from "./engine.mjs";
import { makeHttpServer } from "./http.mjs";

const config=readConfig();
const engine=createPiEngine(config);
const server=makeHttpServer(engine);
server.listen(config.port,config.host,()=>{
  console.log("DOMINION Pi Durable 1.7.0: http://"+config.host+":"+server.address().port);
  console.log("Provider: "+config.provider+" / "+config.model+
    " | tools: "+(config.enableActions?"coding":"read-only"));
});
async function shutdown(){
  server.close();
  await engine.close();
  process.exit(0);
}
process.once("SIGTERM",()=>void shutdown());
process.once("SIGINT",()=>void shutdown());
