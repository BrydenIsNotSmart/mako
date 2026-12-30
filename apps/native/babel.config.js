const path = require('node:path');
const src = path.join(__dirname, 'src'), web = path.join(__dirname, 'web');
/** For TVs with a browser, Expo writes the addresses of react-native-web into every file. The app's own files get what is in `web` instead. */
const own = () => ({ visitor: { ImportDeclaration(p, state) { const f = state.filename ?? ''; if (p.node.source.value === 'react-native' && (f.startsWith(src) || f.startsWith(web))) p.node.source.value = 'mako-native'; } } });
module.exports = (api) => { const on = api.caller((c) => c?.platform === 'web'); return { presets: ['babel-preset-expo'], plugins: on ? [own] : [] }; };
