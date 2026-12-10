import { mount } from "svelte";
import { App } from "./lib/app.svelte";
import "@xterm/xterm/css/xterm.css";
import "./ui/base.css";
import Page from "./ui/App.svelte";

mount(Page, { target: document.getElementById("app")!, props: { app: new App() } });
