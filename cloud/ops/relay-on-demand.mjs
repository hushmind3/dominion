// Apply only to the original deployed index.js (e5d93baa-b266-4e31-a36f-8e2f360029a3).
// The branch1 cloud/src/index.js lacks the production device routes.
// Use a 5-minute recovery trigger. Fail closed on a different bundle.
export function diet(s){
 const replace=(a,b)=>{if(s.split(a).length!==2)throw Error('unexpected: '+a);s=s.replace(a,()=>b)};
 replace('DVC_ONLINE_SECONDS = 90;', 'DVC_ONLINE_SECONDS = 165;');
 replace('DVC_HEARTBEAT_SECONDS = 60;', 'DVC_HEARTBEAT_SECONDS = 120;');
 replace('DVC_RELAY_POLL_CAP_SECONDS = 5;', 'DVC_RELAY_POLL_CAP_SECONDS = 25;');
 replace('last_seen=excluded.last_seen").bind(user.id, deviceId', "last_seen=excluded.last_seen WHERE cloud_devices.status IS NOT 'online' OR cloud_devices.last_seen IS NULL OR cloud_devices.last_seen<=excluded.last_seen-120 OR cloud_devices.name IS NOT excluded.name OR cloud_devices.platform IS NOT excluded.platform OR cloud_devices.models IS NOT excluded.models\").bind(user.id, deviceId");
 replace('if (!owned) return err("Unknown device", 404);','if (!owned || owned.status === "removed") return err("Unknown device", 404);');
 replace('setTimeout(resolve, first2 ? 400 : 900)','setTimeout(resolve, Math.max(0, Math.min(deadline - Date.now(), first2 ? 1300 : 4000)))');
 replace('if (event.cron === "* * * * *") {',`if (event.cron === "* * * * *" || event.cron === "*/5 * * * *") {
      const maintenance = new Date(event.scheduledTime).getUTCMinutes() === 0;
      if (!maintenance && env.DB) {
        const active = await env.DB.prepare("SELECT 1 AS active FROM cloud_agent_jobs WHERE status IN ('queued','running') UNION ALL SELECT 1 FROM cloud_work_sessions WHERE status IN ('queued','running') LIMIT 1").first();
        if (!active) return;
      }`);
 replace("if (env.DB) ctx.waitUntil(dvcCleanup(env));","if (maintenance && env.DB) ctx.waitUntil(dvcCleanup(env));");
 replace('let body2 = null;\n          try {\n            body2 = JSON.parse(row.body);',`if (url.searchParams.get("once") === "1") {
            await env.DB.prepare("UPDATE cloud_devices SET status='offline' WHERE user_id=? AND device_id=? AND status='online'").bind(user.id, deviceId).run().catch(()=>{});
          }
          let body2 = null;
          try {
            body2 = JSON.parse(row.body);`);
 return s;
}
