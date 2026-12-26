import { Component, type ErrorInfo, type ReactNode } from "react";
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

interface ErrorBoundaryState {
  hasError: boolean;
  errorMessage: string;
}

class AppErrorBoundary extends Component<{ children: ReactNode }, ErrorBoundaryState> {
  state: ErrorBoundaryState = { hasError: false, errorMessage: "" };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      errorMessage: error?.message || "Unexpected rendering error",
    };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("[WindPulse UI ErrorBoundary]", error, info);
  }

  render() {
    if (this.state.hasError) {
      return (
        <div className="flex-1 flex flex-col items-center justify-center p-6 text-center bg-background text-foreground gap-3">
          <p className="text-sm font-semibold">WindPulse encountered a display error</p>
          <p className="text-xs text-muted-foreground max-w-md font-mono break-all">
            {this.state.errorMessage}
          </p>
          <button
            type="button"
            onClick={() => window.location.reload()}
            className="px-4 py-2 rounded-lg bg-primary text-primary-foreground text-xs font-semibold hover:opacity-90"
          >
            Reload Interface
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}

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
        <AppErrorBoundary>
          <Routes>
            <Route path="/" element={<Index />} />
            <Route path="/preview" element={<PreviewWindow />} />
            <Route path="/mini" element={<MiniControllerWindow />} />
            <Route path="/ringlight" element={<RingLightWindow />} />
            <Route path="*" element={<NotFound />} />
          </Routes>
        </AppErrorBoundary>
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
