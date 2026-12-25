import { motion } from "framer-motion";

type Status = "initializing" | "ready" | "active" | "disconnected";

const statusConfig: Record<Status, { label: string; bgClass: string }> = {
  initializing: { label: "Ready to connect", bgClass: "bg-success/10 text-success border border-success/20" },
  ready: { label: "Ready", bgClass: "bg-success/10 text-success border border-success/20" },
  active: { label: "Active", bgClass: "bg-success/15 text-success border border-success/25" },
  disconnected: { label: "Disconnected", bgClass: "bg-destructive/10 text-destructive border border-destructive/20" },
};

const StatusBadge = ({
  status,
  count,
  compact = false,
}: {
  status: Status;
  count?: number;
  compact?: boolean;
}) => {
  const cfg = statusConfig[status];

  return (
    <motion.div
      layout
      className={`inline-flex items-center justify-center whitespace-nowrap shrink-0 font-semibold ${
        compact ? "rounded-md px-2 py-0.5 text-[10px]" : "rounded-lg px-2.5 py-1 text-[11px]"
      } ${cfg.bgClass}`}
    >
      {cfg.label}{count && count > 0 ? ` · ${count}` : ""}
    </motion.div>
  );
};

export default StatusBadge;
export type { Status };
