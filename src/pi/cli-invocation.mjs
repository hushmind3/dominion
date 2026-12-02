import { existsSync } from "node:fs";
import {fileURLToPath} from "node:url";

// Pi v1.7.0 example getPiInvocation() uses process.argv[1] as the child
// process entry. In an embedded SDK host this otherwise re-launches the
// DOMINION server rather than the Pi CLI (upstream issue #9872).
export function officialPiCli(entryUrl=import.meta.resolve("@earendil-works/pi-coding-agent"),exists=existsSync){
  const cli=fileURLToPath(new URL("./bundle/cli.js",entryUrl));
  if(!exists(cli))throw new Error("Installed stock Pi CLI missing: "+cli);
  return cli;
}
let originalEntrypoint;
export function configurePiCliForSubagents({argv=process.argv,cli=officialPiCli()}={}){
  if(argv[1]===cli)return {cli,changed:false};
  if(originalEntrypoint===undefined)originalEntrypoint=argv[1];
  argv[1]=cli;
  // Stable process-wide setting: the upstream official extension reads argv
  // at every spawn, and a scoped async override would race across sessions.
  return {cli,changed:true};
}
export function originalHostEntrypoint(){return originalEntrypoint;}
