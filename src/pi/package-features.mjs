import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";

// The official npm package explicitly includes "examples" in its published
// files list. Resolve these from the exact installed Pi version, not main/HEAD.
export function bundledPiFeatures(
  entryUrl=import.meta.resolve("@earendil-works/pi-coding-agent"),
  exists=existsSync
){
  const relative=name=>fileURLToPath(new URL("../examples/extensions/"+name,entryUrl));
  const subagent=relative("subagent/index.ts");
  const plan=relative("plan-mode/index.ts");
  const permission=relative("permission-gate.ts");
  const protectedPaths=relative("protected-paths.ts");
  const presets=fileURLToPath(new URL("../examples/extensions/subagent/prompts",entryUrl));
  const paths=[subagent,plan,permission,protectedPaths,presets];
  const missing=paths.filter(path=>!exists(path));
  if(missing.length)throw new Error("Official Pi package is missing its 1.7.0 examples: "+missing.join(", "));
  return {
    extensions:[subagent,plan,permission,protectedPaths],
    promptTemplates:[presets],
    sources:{
      subagent:"packages/coding-agent/examples/extensions/subagent/index.ts",
      planMode:"packages/coding-agent/examples/extensions/plan-mode/index.ts",
      permissionGate:"packages/coding-agent/examples/extensions/permission-gate.ts",
      protectedPaths:"packages/coding-agent/examples/extensions/protected-paths.ts",
      promptTemplates:"packages/coding-agent/examples/extensions/subagent/prompts"
    }
  };
}
