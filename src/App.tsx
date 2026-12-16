import { useState } from "react";
import TopMenuBar from "./components/TopMenuBar";
import Player from "./components/Player";
import Library from "./components/Library";
import "./App.css";

function App() {
  const [menuMsg, setMenuMsg] = useState<string | null>(null);

  return (
    <div className="app">
      <TopMenuBar
        onItem={(i) =>
          setMenuMsg(`Menú: opción ${i + 1} (pendiente de definir)`)
        }
      />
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
