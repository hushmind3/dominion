import {launchConfig,prepareProfile} from './start-pi-web.mjs';
const config=launchConfig();
await prepareProfile(config.agentDir);
console.log('Prepared stock Pi profile: '+config.agentDir);
