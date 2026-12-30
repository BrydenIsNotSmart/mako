import { router } from 'expo-router';
import { enableScreens } from 'react-native-screens';
import { root } from './focus.ts';
import { tv } from './tv.ts';
/** Back, when no page has a use for it: one page back, and out of Mako from the first. */
root.back = () => { if (router.canGoBack()) router.back(); else tv.leave(); };
// Off in browsers, where the tabs that are not open would shine through.
enableScreens(true);
