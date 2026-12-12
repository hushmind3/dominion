import autonomy from './ui_autonomy_screen.js';
import serviceAccount from './ui_service_account_screen.js';
const screens=new Map([[autonomy.route,autonomy],[serviceAccount.route,serviceAccount]]);

// Screen definitions contain presentation and bounded commands, never account
// credentials, LLM instructions, payment authority or a tool execution bypass.
export async function nativeUiRoute(request, user) {
  if (!user?.id) return new Response('Unauthorized', {status:401});
  const url=new URL(request.url);
  const definition=screens.get(url.pathname.replace(/^\/v1\/ui\/screens\//,''));
  if (request.method!=='GET'||!definition) return new Response('Not found',{status:404});
  const body=JSON.stringify(definition);
  const hash=await crypto.subtle.digest('SHA-256',new TextEncoder().encode(body));
  const etag='"a4-ui-'+Array.from(new Uint8Array(hash),b=>b.toString(16).padStart(2,'0')).join('')+'"';
  const headers={'content-type':'application/json; charset=utf-8','cache-control':'private, no-cache','etag':etag};
  if(request.headers.get('if-none-match')===etag)return new Response(null,{status:304,headers});
  return new Response(body,{headers});
}
