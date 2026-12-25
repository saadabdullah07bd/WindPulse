export default function RingLightWindow() {
  // Click-through perimeter softbox ring glow (window.set_ignore_cursor_events(true) is active)
  return (
    <div
      className="h-screen w-screen pointer-events-none select-none overflow-hidden"
      style={{
        background: "transparent",
        boxShadow:
          "inset 0 0 64px 28px rgba(255, 248, 236, 0.92), inset 0 0 18px 8px rgba(255, 255, 255, 0.98)",
        borderRadius: "18px",
      }}
    />
  );
}
