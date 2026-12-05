/* @refresh reload */
/** Entry of the quick map check popup window (mapcheck.html) */
import { render } from "solid-js/web";
import "../styles/tokens.css";
import "../styles/mapcheck.css";
import { MapCheckPopup } from "./MapCheckPopup";

render(() => <MapCheckPopup />, document.getElementById("root") as HTMLElement);
