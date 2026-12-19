// The part of the wasm-bindgen glue (vacationdestination.js, which
// `wasm-bindgen --target web` writes beside the page) that start.ts uses:
// the default export fetches the module next to it, instantiates it and
// runs its start.
export default function init(): Promise<unknown>;
