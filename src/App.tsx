import { useState } from "react";
import TopMenuBar, { MenuAction } from "./components/TopMenuBar";
import Player from "./components/Player";
import Library from "./components/Library";
import "./App.css";

function App() {
  const [menuMsg, setMenuMsg] = useState<string | null>(null);

  const handleAction = (action: MenuAction) => {
    setMenuMsg(`Menú: ${action} (pendiente de implementar)`);
  };

  return (
    <div className="app">
      <TopMenuBar onAction={handleAction} />
      <div className="main">
        <Player />
        <Library />
      </div>
      <footer className="status-bar">
        <span>{menuMsg ?? "Listo"}</span>
        <span>OndaLibrary</span>
      </footer>
    </div>
  );
}

export default App;
