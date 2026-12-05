/* @refresh reload */
import { render } from "solid-js/web";
import { applySavedThemeEarly } from "./themes";

// The theme before anything renders: no dark flash for Agora Light users
applySavedThemeEarly();

// Switch between old and new architecture:
// import App from "./App";           // Original monolithic app
import App from "./AppRefactored";    // New component-based architecture

render(() => <App />, document.getElementById("root") as HTMLElement);
