const fs = require("node:fs");
const vm = require("node:vm");
const assert = require("node:assert/strict");
const html = fs.readFileSync("android/assets/playback.html","utf8");
const source = html.match(/<script>([\s\S]*?)<\/script>/)[1];
const handlers = {};
let config, closed = false, token = "";
class Player {
  constructor(options){ config = options; }
  addListener(key,fn){ handlers[key]=fn; }
  connect(){config.getOAuthToken(value => token=value);return Promise.resolve(true);}
  disconnect(){closed=true;}
}
const mock = vm.createContext({window:{addEventListener:(k,v)=>handlers[k]=v}, Spotify:{Player}});
vm.runInContext(source+";window.onSpotifyWebPlaybackSDKReady()",mock);
const status=()=>Array.from(vm.runInContext("bridge.status()",mock));
assert.deepEqual(status(), ["","",true]);
vm.runInContext('bridge.supply("dummy")',mock);
assert.equal(token,"dummy");
handlers.ready({device_id:"selected-device"});
assert.deepEqual(status(),["selected-device","",false]);
config.getOAuthToken(value => token=value);
vm.runInContext('bridge.supply("renewed")',mock);
assert.equal(token,"renewed");
handlers.initialization_error();
assert.equal(status()[1],"initialization_error");
handlers.pagehide();
assert.equal(closed,true);
console.log("Web SDK mock passed initial token, ready, token renewal, fallback and disconnect");
