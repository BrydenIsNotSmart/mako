const { existsSync } = require('node:fs');
const path = require('node:path');
const { getDefaultConfig } = require('expo/metro-config');

const config = getDefaultConfig(__dirname), usual = config.resolver.resolveRequest, own = (f) => ['.tsx', '.ts'].map((x) => path.join(__dirname, 'web', f + x)).find(existsSync), src = path.join(__dirname, 'src') + path.sep;
/** The app for TVs with a browser is the Android TV app. What only Android has is replaced by a file of the same name in `web`: packages for the app's own files only, and the app's files for everyone. */
config.resolver.resolveRequest = (context, name, platform) => {
  const go = () => (usual ?? context.resolveRequest)(context, name, platform); if (platform !== 'web') return go();
  if (name === 'mako-native') return { type: 'sourceFile', filePath: own('react-native') };
  const from = context.originModulePath; if (from.startsWith(path.join(__dirname, 'web'))) return go();
  if (!name.startsWith('.')) { const f = from.startsWith(src) && own(name); return f ? { type: 'sourceFile', filePath: f } : go(); }
  const at = path.resolve(path.dirname(from), name), f = at.startsWith(src) ? own(path.relative(src, at).replace(/\.tsx?$/, '')) : at === path.join(__dirname, 'modules', 'caps') ? own('caps') : undefined;
  return f ? { type: 'sourceFile', filePath: f } : go();
};
module.exports = config;
