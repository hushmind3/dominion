// Local stdio MCP fixture for CI: tests the official Pi MCP client, not a
// production MCP server. JSON-RPC 2.0 messages use one JSON object per line.
import {createInterface} from "node:readline";
import {writeFileSync} from "node:fs";
if(process.env.DOMINION_MCP_E2E_PID_FILE)writeFileSync(process.env.DOMINION_MCP_E2E_PID_FILE,String(process.pid));
const send=value=>process.stdout.write(JSON.stringify(value)+"\n");
const rl=createInterface({input:process.stdin,crlfDelay:Infinity});
for await(const line of rl){
  let request;
  try{request=JSON.parse(line);}catch{continue;}
  if(request.id===undefined)continue;
  let result;
  if(request.method==="initialize")result={
    protocolVersion:request.params?.protocolVersion??"2025-03-26",
    capabilities:{tools:{listChanged:false}},
    serverInfo:{name:"dominion-ci-mcp-fixture",version:"1.0.0"}
  };
  else if(request.method==="tools/list")result={
    tools:[{name:"echo",description:"Returns the input text with MCP evidence",
      inputSchema:{type:"object",properties:{message:{type:"string"}},required:["message"]}}]
  };
  else if(request.method==="tools/call"){
    if(request.params?.name!=="echo")result={content:[{type:"text",text:"UNKNOWN_TOOL"}],isError:true};
    else result={content:[{type:"text",text:"MCP_TOOL_EXECUTED:"+String(request.params.arguments?.message??"")}],isError:false};
  }else if(request.method==="ping")result={};
  else{send({jsonrpc:"2.0",id:request.id,error:{code:-32601,message:"Unknown method"}});continue;}
  send({jsonrpc:"2.0",id:request.id,result});
}
