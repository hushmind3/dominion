// Test-only inspection of official Pi's self-contained HTML export format.
// Pi embeds base64 JSON in <script id="session-data"> (v1.7.0 source).
export function parseOfficialPiHtml(html){
  const match=html.match(/<script id="session-data" type="application\/json">([^<]+)<\/script>/);
  if(!match)throw new Error("Official Pi session-data payload is missing");
  const content=Buffer.from(match[1].trim(),"base64").toString("utf8");
  const data=JSON.parse(content);
  if(!Array.isArray(data.entries))throw new Error("Native Pi HTML export has no session entries");
  return data;
}
