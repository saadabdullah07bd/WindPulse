import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { HashRouter, Route, Routes, useLocation } from "react-router-dom";
import { Toaster as Sonner } from "@/components/ui/sonner";
import { Toaster } from "@/components/ui/toaster";
import { TooltipProvider } from "@/components/ui/tooltip";
import TitleBar from "@/components/TitleBar";
import Index from "./pages/Index";
import NotFound from "./pages/NotFound";
import PreviewWindow from "./pages/PreviewWindow";
import MiniControllerWindow from "./pages/MiniControllerWindow";
import RingLightWindow from "./pages/RingLightWindow";

const queryClient = new QueryClient();

function AppShell() {
  const location = useLocation();
  const hideChrome =
    location.pathname === "/preview" ||
    location.pathname === "/mini" ||
    location.pathname === "/ringlight";

  return (
    <div className="flex flex-col h-screen">
      {!hideChrome && <TitleBar />}
      <div className="flex-1 overflow-hidden">
        <Routes>
          <Route path="/" element={<Index />} />
          <Route path="/preview" element={<PreviewWindow />} />
          <Route path="/mini" element={<MiniControllerWindow />} />
          <Route path="/ringlight" element={<RingLightWindow />} />
          <Route path="*" element={<NotFound />} />
        </Routes>
      </div>
    </div>
  );
}

const App = () => {
  return (
    <QueryClientProvider client={queryClient}>
      <TooltipProvider>
        <Toaster />
        <Sonner />
        <HashRouter>
          <AppShell />
        </HashRouter>
      </TooltipProvider>
    </QueryClientProvider>
  );
};

export default App;
