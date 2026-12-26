import {
  useState,
  useRef,
  useEffect,
  useLayoutEffect,
  useCallback,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { motion, AnimatePresence } from "framer-motion";
import { ChevronDown, Check } from "lucide-react";

interface CustomSelectProps {
  value: string;
  onChange: (value: string) => void;
  options: string[];
  label?: string;
  placeholder?: string;
  renderLabel?: (option: string) => ReactNode;
  renderSuffix?: (option: string) => ReactNode;
  hideTriggerSuffix?: boolean;
}

interface MenuLayout {
  placement: "up" | "down";
  left: number;
  minWidth: number;
  maxWidth: number;
  top?: number;
  bottom?: number;
  maxHeight: number;
}

const CustomSelect = ({
  value,
  onChange,
  options,
  label,
  placeholder,
  renderLabel,
  renderSuffix,
  hideTriggerSuffix = false,
}: CustomSelectProps) => {
  const [open, setOpen] = useState(false);
  const [menuLayout, setMenuLayout] = useState<MenuLayout | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  const computeMenuLayout = useCallback(() => {
    const trigger = triggerRef.current;
    if (!trigger) return;

    const rect = trigger.getBoundingClientRect();
    const viewportW = window.innerWidth || 1024;
    const viewportH = window.innerHeight || 768;
    const gap = 6;
    const margin = 8;

    const spaceBelow = Math.max(0, viewportH - rect.bottom - gap - margin);
    const spaceAbove = Math.max(0, rect.top - gap - margin);
    const estimatedHeight = Math.min(300, Math.max(options.length, 1) * 38 + 14);

    // Automatically flip upward ("drop-up") when space below cannot comfortably fit the list.
    const openUp =
      (spaceBelow < estimatedHeight || spaceBelow < 160) && spaceAbove > spaceBelow;
    const availableSpace = openUp ? spaceAbove : spaceBelow;
    const maxHeight = Math.max(110, Math.min(320, availableSpace));

    const maxWidth = Math.max(180, Math.min(440, viewportW - margin * 2));
    const minWidth = Math.min(Math.max(rect.width, renderSuffix ? 210 : 140), maxWidth);
    const measuredW = menuRef.current?.offsetWidth || minWidth;
    const effectiveW = Math.min(Math.max(minWidth, measuredW), maxWidth);
    const left = Math.min(
      Math.max(margin, rect.left),
      Math.max(margin, viewportW - effectiveW - margin)
    );

    setMenuLayout(
      openUp
        ? {
            placement: "up",
            left,
            minWidth,
            maxWidth,
            bottom: Math.max(margin, viewportH - rect.top + gap),
            maxHeight,
          }
        : {
            placement: "down",
            left,
            minWidth,
            maxWidth,
            top: Math.max(margin, rect.bottom + gap),
            maxHeight,
          }
    );
  }, [options.length, renderSuffix]);

  useLayoutEffect(() => {
    if (!open) return;
    computeMenuLayout();
    const raf = typeof requestAnimationFrame === "function"
      ? requestAnimationFrame(() => computeMenuLayout())
      : undefined;
    return () => {
      if (raf !== undefined && typeof cancelAnimationFrame === "function") {
        cancelAnimationFrame(raf);
      }
    };
  }, [open, computeMenuLayout]);

  useEffect(() => {
    if (!open) return;

    const onMouseDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        containerRef.current?.contains(target) ||
        menuRef.current?.contains(target)
      ) {
        return;
      }
      setOpen(false);
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };

    const onViewportChange = (e: Event) => {
      if (e.type === "scroll" && menuRef.current?.contains(e.target as Node)) {
        return;
      }
      computeMenuLayout();
    };

    document.addEventListener("mousedown", onMouseDown);
    document.addEventListener("keydown", onKeyDown);
    window.addEventListener("resize", onViewportChange);
    window.addEventListener("scroll", onViewportChange, true);

    return () => {
      document.removeEventListener("mousedown", onMouseDown);
      document.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("resize", onViewportChange);
      window.removeEventListener("scroll", onViewportChange, true);
    };
  }, [open, computeMenuLayout]);

  const menuPortal =
    typeof document !== "undefined"
      ? createPortal(
          <AnimatePresence>
            {open && menuLayout && (
              <motion.div
                ref={menuRef}
                data-placement={menuLayout.placement}
                initial={{
                  opacity: 0,
                  y: menuLayout.placement === "up" ? 4 : -4,
                  scale: 0.98,
                }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={{
                  opacity: 0,
                  y: menuLayout.placement === "up" ? 4 : -4,
                  scale: 0.98,
                }}
                transition={{ duration: 0.14, ease: [0.22, 1, 0.36, 1] }}
                className="fixed z-[9999] rounded-xl bg-card border border-border overflow-hidden"
                style={{
                  left: menuLayout.left,
                  width: "max-content",
                  minWidth: menuLayout.minWidth,
                  maxWidth: menuLayout.maxWidth,
                  top: menuLayout.top,
                  bottom: menuLayout.bottom,
                  boxShadow:
                    "0 12px 34px -4px rgb(0 0 0 / 0.18), 0 4px 12px -2px rgb(0 0 0 / 0.1)",
                }}
              >
                <div
                  className="py-1 overflow-y-auto scrollbar-minimal"
                  style={{ maxHeight: menuLayout.maxHeight }}
                >
                  {options.map((opt) => (
                    <button
                      key={opt}
                      type="button"
                      onClick={() => {
                        onChange(opt);
                        setOpen(false);
                      }}
                      className={`
                        w-full flex items-center justify-between gap-2 px-3 py-2 text-[13px] transition-colors text-left
                        ${
                          opt === value
                            ? "text-primary bg-primary/8 font-medium"
                            : "text-foreground hover:bg-secondary/80"
                        }
                      `}
                    >
                      <span className="flex items-center justify-between gap-2 min-w-0 flex-1 pr-1">
                        <span className="whitespace-normal break-words leading-snug">
                          {renderLabel ? renderLabel(opt) : opt}
                        </span>
                        {renderSuffix?.(opt) && (
                          <span className="text-[10px] text-muted-foreground font-normal shrink-0 whitespace-nowrap">
                            {renderSuffix(opt)}
                          </span>
                        )}
                      </span>
                      {opt === value && (
                        <Check size={14} className="text-primary shrink-0" />
                      )}
                    </button>
                  ))}
                </div>
              </motion.div>
            )}
          </AnimatePresence>,
          document.body
        )
      : null;

  return (
    <div className="space-y-1.5 min-w-0" ref={containerRef}>
      {label && (
        <label className="text-[11px] font-medium text-muted-foreground block truncate">
          {label}
        </label>
      )}
      <div className="relative">
        <button
          ref={triggerRef}
          type="button"
          title={value ? String(value) : undefined}
          onClick={() => setOpen((o) => !o)}
          className={`
            w-full flex items-center justify-between gap-1.5 rounded-xl 
            bg-secondary/60 border px-2.5 py-2 text-[13px] text-foreground 
            transition-all duration-200 cursor-pointer text-left
            ${
              open
                ? "border-primary/30 bg-card ring-2 ring-primary/10"
                : "border-transparent hover:bg-secondary"
            }
          `}
        >
          <span
            className={`truncate min-w-0 flex-1 ${value ? "" : "text-muted-foreground/60"}`}
          >
            {value
              ? renderLabel
                ? renderLabel(value)
                : value
              : placeholder || "Select..."}
            {!hideTriggerSuffix && value && renderSuffix?.(value) && (
              <span className="text-[10px] text-muted-foreground font-normal ml-1.5">
                {renderSuffix(value)}
              </span>
            )}
          </span>
          <motion.div
            animate={{ rotate: open ? 180 : 0 }}
            transition={{ duration: 0.2, ease: "easeInOut" }}
            className="shrink-0"
          >
            <ChevronDown size={14} className="text-muted-foreground shrink-0" />
          </motion.div>
        </button>

        {menuPortal}
      </div>
    </div>
  );
};

export default CustomSelect;
