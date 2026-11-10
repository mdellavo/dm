import { mount } from "svelte";
import App from "./App.svelte";
import "./app.css";
import { registerWorker } from "./lib/push";

mount(App, { target: document.getElementById("app")! });
registerWorker();
