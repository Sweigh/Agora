/* @refresh reload */
import { render } from "solid-js/web";

// Switch between old and new architecture:
// import App from "./App";           // Original monolithic app
import App from "./AppRefactored";    // New component-based architecture

render(() => <App />, document.getElementById("root") as HTMLElement);
