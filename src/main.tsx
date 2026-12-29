import { render } from "solid-js/web";
import "./index.css";
import App from "./App";

window.addEventListener("contextmenu", (e) => {
  e.preventDefault();
});

const root = document.getElementById("root");
if (root) {
  render(() => <App />, root);
}
