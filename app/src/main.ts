import "@fontsource-variable/hanken-grotesk";
import "@fontsource/marcellus";
import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { useLook } from "./lib/look";

useLook();
mount(App, { target: document.body });
