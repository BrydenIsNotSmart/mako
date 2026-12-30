export const scheduleOnRN = <A extends unknown[]>(f: (...a: A) => void, ...a: A) => f(...a);
