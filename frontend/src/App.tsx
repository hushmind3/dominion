import {usePiWorkspace} from "./hooks/usePiWorkspace";
import {SessionSidebar} from "./components/SessionSidebar";
import {WorkspaceHeader} from "./components/WorkspaceHeader";
import {ConversationPane} from "./components/ConversationPane";
import {InspectorPanel} from "./components/InspectorPanel";
import {ModelDialog} from "./components/ModelDialog";
import {PiExtensionDialog} from "./components/PiExtensionDialog";

// Composition only. Pi state and React views live in independently testable modules.
export default function App(){
  const vm=usePiWorkspace();
  return <div className="app">
    <SessionSidebar vm={vm}/>
    <main className="main">
      <WorkspaceHeader vm={vm}/>
      <div className="content">
        <ConversationPane vm={vm}/>
        <InspectorPanel vm={vm}/>
      </div>
    </main>
    <ModelDialog vm={vm}/>
    <PiExtensionDialog vm={vm}/>
  </div>;
}
