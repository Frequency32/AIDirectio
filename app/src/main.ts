import "@fontsource-variable/hanken-grotesk";
import "@fontsource/marcellus";
import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { beginLanguage } from "./lib/language.svelte";
import { useLook } from "./lib/look";

useLook();
void beginLanguage().then(() => mount(App, { target: document.body }));
