import { mount } from "svelte";

import App from "./App.svelte";
import type { Backend } from "./lib/backend/types.ts";
import { chooseLanguage, current } from "./lib/i18n/index.svelte.ts";
import { completePlatform } from "./lib/platform.ts";
import "./lib/styles/tokens.css";
import "./lib/styles/base.css";

async function loadBackend(): Promise<Backend> {
  if (import.meta.env.MODE === "fixtures") {
    const { fixtureBackend } = await import("./lib/backend/fixtures.ts");
    // The tests read what the reader asked for.
    Object.assign(window, { fixtureBackend });
    return fixtureBackend;
  }
  return (await import("./lib/backend/tauri.ts")).tauriBackend;
}

completePlatform();

const target = document.querySelector("#app");
if (!target) throw new Error("The page has no element for the app");

current.language = chooseLanguage(navigator.languages);
document.documentElement.lang = current.language;
mount(App, { target, props: { backend: await loadBackend() } });
