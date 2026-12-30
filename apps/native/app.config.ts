import type { ExpoConfig } from 'expo/config';
import { version } from './package.json';

/** Android only installs an update when this number is higher. */
const code = version.split('.').reduce((n, x) => n * 100 + Number(x), 0);

/** One build for phones, tablets and Android TV. EXPO_TV=1 adds the TV launcher entry and banner. */
const config: ExpoConfig = {
  name: 'Mako', slug: 'mako', version, scheme: 'mako', orientation: 'default', userInterfaceStyle: 'dark', backgroundColor: '#0f1626',
  icon: './assets/icon.png',
  android: { package: 'app.mako.client', versionCode: code, adaptiveIcon: { foregroundImage: './assets/icon-front.png', backgroundColor: '#101b36' }, blockedPermissions: ['android.permission.RECORD_AUDIO', 'android.permission.SYSTEM_ALERT_WINDOW', 'android.permission.CAMERA'] },
  ios: { bundleIdentifier: 'app.mako.client', supportsTablet: true, infoPlist: { NSLocalNetworkUsageDescription: 'Mako looks for your media server on your home network.', NSAppTransportSecurity: { NSAllowsArbitraryLoads: true }, UIBackgroundModes: ['audio'] } },
  plugins: [
    ['expo-router', { asyncRoutes: false }], 'expo-secure-store', 'expo-image', 'expo-video',
    ['expo-font', { fonts: [400, 500, 600, 700, 800].map((w) => `./assets/fonts/Archivo-${w}.ttf`).concat('./assets/fonts/Archivo-Wide.ttf') }],
    ['expo-splash-screen', { image: './assets/splash.png', imageWidth: 130, backgroundColor: '#0f1626' }],
    // Servers at home speak plain HTTP on the local network. Away from home the address is always HTTPS.
    // Code that nobody calls stays out of the app, and its libraries are packed, which more than halves what a phone has to load.
    ['expo-build-properties', { android: { usesCleartextTraffic: true, minSdkVersion: 26, enableMinifyInReleaseBuilds: true, enableShrinkResourcesInReleaseBuilds: true, useLegacyPackaging: true } }],
    ['@react-native-tvos/config-tv', { androidTVRequired: false, androidTVBanner: './assets/banner.png' }],
  ],
  // The same screens for TVs with a browser. The server hands them out under this address.
  web: { bundler: 'metro', output: 'single' },
  experiments: { typedRoutes: false, ...(process.env.MAKO_TV && { baseUrl: '/tv' }) },
};
export default config;
