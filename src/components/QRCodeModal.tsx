import { useEffect, useState, useCallback, useRef } from "react";
import { motion, AnimatePresence } from "framer-motion";
import { X, RefreshCw, QrCode, Smartphone, CheckCircle2, AlertCircle, Loader2, Check, Plus } from "lucide-react";
import QRCode from "qrcode";

interface QRCodeModalProps {
  open: boolean;
  onClose: () => void;
  onDeviceConnected?: (serial: string) => void;
  isElectron: boolean;
  addLog: (message: string, type?: "info" | "success" | "warning" | "error") => void;
  refreshDevices: () => Promise<void>;
}

export type PairingStage = "ready" | "pairing" | "connecting" | "success" | "error";

export const QRCodeModal = ({
  open,
  onClose,
  onDeviceConnected,
  isElectron,
  addLog,
  refreshDevices,
}: QRCodeModalProps) => {
  const [qrDataUrl, setQrDataUrl] = useState<string>("");
  const [serviceName, setServiceName] = useState<string>("");
  const [password, setPassword] = useState<string>("");
  const [pairingStage, setPairingStage] = useState<PairingStage>("ready");
  const [statusMessage, setStatusMessage] = useState<string>("Ready to scan");
  const pollTimerRef = useRef<ReturnType<typeof setInterval> | null>(null);
  const isCancelledRef = useRef<boolean>(false);
  const pairingStageRef = useRef<PairingStage>("ready");
  const serviceNameRef = useRef<string>("");
  const passwordRef = useRef<string>("");
  const addLogRef = useRef(addLog);
  const refreshDevicesRef = useRef(refreshDevices);
  const onDeviceConnectedRef = useRef(onDeviceConnected);
  const onCloseRef = useRef(onClose);

  useEffect(() => { addLogRef.current = addLog; }, [addLog]);
  useEffect(() => { refreshDevicesRef.current = refreshDevices; }, [refreshDevices]);
  useEffect(() => { onDeviceConnectedRef.current = onDeviceConnected; }, [onDeviceConnected]);
  useEffect(() => { onCloseRef.current = onClose; }, [onClose]);

  // Extract host from "ip:port" or "[ipv6]:port"
  const extractHost = (addr: string) => {
    const idx = addr.lastIndexOf(":");
    return idx > 0 ? addr.slice(0, idx) : addr;
  };

  // Generate pairing credentials and QR payload
  const generateNewQR = useCallback(async () => {
    // Android 11+ AOSP Wireless Debugging QR Schema:
    // WIFI:T:ADB;S:<SERVICE_NAME>;P:<PASSWORD>;;
    const randomHex = Math.random().toString(36).substring(2, 8).toLowerCase();
    const svcName = `studio-${randomHex}`;
    const pwd = Math.floor(100000 + Math.random() * 900000).toString();
    const payload = `WIFI:T:ADB;S:${svcName};P:${pwd};;`;

    serviceNameRef.current = svcName;
    passwordRef.current = pwd;
    pairingStageRef.current = "ready";
    setServiceName(svcName);
    setPassword(pwd);
    setPairingStage("ready");
    setStatusMessage("Scan this QR code with your phone");

    try {
      const url = await QRCode.toDataURL(payload, {
        errorCorrectionLevel: "M",
        margin: 2,
        width: 280,
        color: {
          dark: "#000000",
          light: "#ffffff",
        },
      });
      setQrDataUrl(url);
    } catch (err) {
      console.error("QR Code generation error:", err);
    }
  }, []);

  // Initialize or re-generate when modal opens
  useEffect(() => {
    if (open) {
      isCancelledRef.current = false;
      generateNewQR();
    } else {
      isCancelledRef.current = true;
      if (pollTimerRef.current) {
        clearInterval(pollTimerRef.current);
        pollTimerRef.current = null;
      }
    }
  }, [open, generateNewQR]);

  // Active mDNS pairing watcher when modal is open
  useEffect(() => {
    if (!open || !isElectron || !password) return;

    let inFlight = false;
    const setStage = (stage: PairingStage) => {
      pairingStageRef.current = stage;
      setPairingStage(stage);
    };

    const checkMdnsAndPair = async () => {
      if (inFlight || isCancelledRef.current || !window.windpulse?.adbMdndServices) return;
      if (pairingStageRef.current !== "ready") return;
      inFlight = true;

      try {
        const mdnsRes = await window.windpulse.adbMdndServices();
        if (isCancelledRef.current) return;

        if (mdnsRes.success && mdnsRes.services && mdnsRes.services.length > 0) {
          const pairingServices = mdnsRes.services.filter((s) => s.type.includes("pairing"));
          // Prefer exact QR service name match and IPv4 address over link-local IPv6
          const pairingService =
            pairingServices.find((s) => s.name === serviceNameRef.current && !s.address.startsWith("[")) ||
            pairingServices.find((s) => s.name === serviceNameRef.current) ||
            pairingServices.find((s) => !s.address.startsWith("[")) ||
            pairingServices[0];

          if (pairingService && pairingStageRef.current === "ready") {
            setStage("pairing");
            setStatusMessage(`Device detected at ${pairingService.address}. Pairing...`);
            addLogRef.current(`QR pairing match detected at ${pairingService.address}`, "info");

            const initialDevs = await window.windpulse.adbDevices();
            const preExistingSerials = new Set(
              (initialDevs.devices || [])
                .filter((d) => d.state === "device")
                .map((d) => d.serial)
            );

            const pairRes = await window.windpulse.adbPair(pairingService.address, passwordRef.current);
            if (isCancelledRef.current) return;

            if (pairRes.success) {
              setStage("connecting");
              setStatusMessage("Paired! Connecting wireless ADB...");
              addLogRef.current(`Paired with ${pairingService.address}`, "success");

              const host = extractHost(pairingService.address);
              let connectedAddr: string | null = null;
              let sawUnauthorized = false;

              const matchesTargetPhone = (serial: string) =>
                !preExistingSerials.has(serial) ||
                serial.startsWith(`${host}:`) ||
                (serial.startsWith("adb-") && serial.includes(pairingService.name.replace(/^studio-/, "")));

              for (let i = 0; i < 24; i++) {
                if (isCancelledRef.current) return;
                await new Promise((r) => setTimeout(r, 500));

                const devs = await window.windpulse.adbDevices();
                const wirelessList = (devs.devices || []).filter(
                  (d) =>
                    d.state === "device" &&
                    (d.serial.includes(":") || d.serial.includes(".") || d.serial.startsWith("adb-"))
                );
                const wirelessDev =
                  wirelessList.find((d) => matchesTargetPhone(d.serial)) ||
                  (i >= 6 ? wirelessList[0] : undefined);
                if (wirelessDev) {
                  connectedAddr = wirelessDev.serial;
                  break;
                }
                if (devs.devices?.some((d) => d.state === "unauthorized")) {
                  sawUnauthorized = true;
                }

                const nextMdns = await window.windpulse.adbMdndServices();
                const connectCandidates = (nextMdns.services || []).filter((s) => s.type.includes("connect"));
                const connectService =
                  connectCandidates.find((s) => extractHost(s.address) === host && !s.address.startsWith("[")) ||
                  connectCandidates.find((s) => extractHost(s.address) === host) ||
                  connectCandidates.find((s) => !s.address.startsWith("[")) ||
                  connectCandidates[0];

                if (connectService) {
                  const connRes = await window.windpulse.adbConnect(connectService.address);
                  if (connRes.success) {
                    await new Promise((r) => setTimeout(r, 250));
                    const postDevs = await window.windpulse.adbDevices();
                    const readyDev = postDevs.devices?.find(
                      (d) =>
                        d.state === "device" &&
                        (d.serial === connectService.address ||
                          d.serial.includes(":") ||
                          d.serial.startsWith("adb-"))
                    );
                    if (readyDev) {
                      connectedAddr = readyDev.serial;
                      break;
                    }
                  }
                }
              }

              if (!isCancelledRef.current) {
                if (connectedAddr) {
                  setStage("success");
                  setStatusMessage(`Connected to ${connectedAddr}!`);
                  addLogRef.current(`Connected to ${connectedAddr}`, "success");
                  if (onDeviceConnectedRef.current) {
                    await onDeviceConnectedRef.current(connectedAddr);
                  } else {
                    await refreshDevicesRef.current();
                  }
                  setTimeout(() => {
                    if (!isCancelledRef.current) onCloseRef.current();
                  }, 1400);
                } else {
                  setStage("error");
                  const msg = sawUnauthorized
                    ? "Paired! Tap 'Allow' on the Wireless Debugging prompt on your phone, then click Scan."
                    : "Paired, but your phone didn't expose Wireless Debugging yet. Toggle Wireless Debugging OFF/ON on your phone and click Scan.";
                  setStatusMessage(msg);
                  addLogRef.current(msg, "warning");
                  await refreshDevicesRef.current();
                }
              }
            } else {
              setStage("error");
              setStatusMessage(`Pairing failed: ${pairRes.error || "Check Wi-Fi / firewall"}`);
              addLogRef.current(`QR Pairing failed: ${pairRes.error}`, "error");
            }
          }
        }
      } catch (err) {
        console.error("mDNS pairing error:", err);
      } finally {
        inFlight = false;
      }
    };

    checkMdnsAndPair();
    pollTimerRef.current = setInterval(checkMdnsAndPair, 500);

    return () => {
      if (pollTimerRef.current) {
        clearInterval(pollTimerRef.current);
        pollTimerRef.current = null;
      }
    };
  }, [open, isElectron, password]);

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
        >
          {/* Backdrop */}
          <div className="absolute inset-0 bg-foreground/20 backdrop-blur-sm" onClick={onClose} />

          {/* Modal Container */}
          <motion.div
            className="relative bg-card border border-border rounded-2xl shadow-2xl w-full max-w-md overflow-hidden z-10 flex flex-col"
            initial={{ scale: 0.92, opacity: 0, y: 16 }}
            animate={{ scale: 1, opacity: 1, y: 0 }}
            exit={{ scale: 0.92, opacity: 0, y: 16 }}
            transition={{ type: "spring", stiffness: 450, damping: 32 }}
          >
            {/* Header */}
            <div className="flex items-center justify-between px-5 py-3.5 border-b border-border bg-secondary/30">
              <div className="flex items-center gap-2.5">
                <div className="w-7 h-7 rounded-lg bg-primary/10 flex items-center justify-center text-primary">
                  <QrCode size={16} />
                </div>
                <div>
                  <h2 className="text-sm font-bold text-foreground">Pair with QR Code</h2>
                  <p className="text-[10px] text-muted-foreground">Android 11+ Wireless Debugging</p>
                </div>
              </div>
              <button
                onClick={onClose}
                className="p-1.5 rounded-lg hover:bg-secondary text-muted-foreground hover:text-foreground transition-colors"
              >
                <X size={15} />
              </button>
            </div>

            {/* Content */}
            <div className="p-5 flex flex-col items-center gap-4 text-center">
              {/* Instructions Banner */}
              <div className="w-full bg-secondary/40 border border-border/80 rounded-xl p-3 text-left space-y-1">
                <div className="flex items-center gap-1.5 text-[11px] font-semibold text-foreground">
                  <Smartphone size={13} className="text-primary" />
                  <span>On your Android phone:</span>
                </div>
                <ol className="text-[10px] text-muted-foreground space-y-0.5 list-decimal list-inside pl-1">
                  <li>Open <strong>Settings → Developer options</strong></li>
                  <li>Turn on <strong>Wireless debugging</strong></li>
                  <li>Tap <strong>"Pair device with QR code"</strong></li>
                  <li>Point your phone's camera at the QR code below</li>
                </ol>
              </div>

              {/* QR Code Graphic Box */}
              <div className="relative p-3 bg-white rounded-2xl border-2 border-border shadow-md overflow-hidden">
                {qrDataUrl ? (
                  <img
                    src={qrDataUrl}
                    alt="Wireless Debugging QR Code"
                    className={`w-56 h-56 rounded-lg select-none transition-opacity duration-200 ${
                      pairingStage !== "ready" && pairingStage !== "error" ? "opacity-10" : "opacity-100"
                    }`}
                  />
                ) : (
                  <div className="w-56 h-56 flex items-center justify-center">
                    <Loader2 size={24} className="animate-spin text-muted-foreground" />
                  </div>
                )}

                {/* Overlay Animation replacing QR code once scanned */}
                <AnimatePresence>
                  {(pairingStage === "pairing" || pairingStage === "connecting") && (
                    <motion.div
                      key={pairingStage}
                      className="absolute inset-0 bg-card/95 backdrop-blur-md rounded-2xl flex flex-col items-center justify-center gap-3 p-4"
                      initial={{ opacity: 0, scale: 0.95 }}
                      animate={{ opacity: 1, scale: 1 }}
                      exit={{ opacity: 0, scale: 0.95 }}
                    >
                      <div className="relative flex items-center justify-center w-14 h-14">
                        <motion.span
                          className="absolute inset-0 rounded-full border-2 border-primary/30"
                          animate={{ scale: [1, 1.3, 1], opacity: [0.8, 0, 0.8] }}
                          transition={{ duration: 1.4, repeat: Infinity, ease: "easeInOut" }}
                        />
                        <div className="w-12 h-12 rounded-full bg-primary/10 flex items-center justify-center text-primary">
                          <Loader2 size={24} className="animate-spin" />
                        </div>
                      </div>
                      <span className="text-xs font-semibold text-foreground">
                        {pairingStage === "pairing" ? "Pairing device..." : "Connecting wirelessly..."}
                      </span>
                    </motion.div>
                  )}
                  {pairingStage === "success" && (
                    <motion.div
                      key="success"
                      className="absolute inset-0 bg-card/95 backdrop-blur-md rounded-2xl flex flex-col items-center justify-center gap-3 p-4"
                      initial={{ opacity: 0, scale: 0.85 }}
                      animate={{ opacity: 1, scale: 1 }}
                      exit={{ opacity: 0 }}
                      transition={{ type: "spring", stiffness: 380, damping: 22 }}
                    >
                      <div className="relative flex items-center justify-center w-16 h-16">
                        <motion.span
                          className="absolute inset-0 rounded-full bg-emerald-500/20"
                          initial={{ scale: 0.6, opacity: 0 }}
                          animate={{ scale: [0.8, 1.25, 1], opacity: [0, 0.6, 0.25] }}
                          transition={{ duration: 0.7, ease: "easeOut" }}
                        />
                        <motion.div
                          className="w-14 h-14 rounded-full bg-emerald-500 text-white flex items-center justify-center shadow-lg shadow-emerald-500/30"
                          initial={{ scale: 0, rotate: -45 }}
                          animate={{ scale: 1, rotate: 0 }}
                          transition={{ type: "spring", stiffness: 450, damping: 20 }}
                        >
                          <Check size={28} strokeWidth={3} />
                        </motion.div>
                        <motion.div
                          className="absolute -top-0.5 -right-0.5 w-6 h-6 rounded-full bg-primary text-primary-foreground flex items-center justify-center shadow-md border-2 border-card"
                          initial={{ scale: 0, rotate: -90 }}
                          animate={{ scale: 1, rotate: 0 }}
                          transition={{ delay: 0.12, type: "spring", stiffness: 450, damping: 18 }}
                        >
                          <Plus size={13} strokeWidth={3} />
                        </motion.div>
                      </div>
                      <span className="text-xs font-bold text-emerald-600">
                        Device Paired & Connected!
                      </span>
                    </motion.div>
                  )}
                </AnimatePresence>
              </div>

              {/* Status Message */}
              <div className="flex items-center gap-2 text-[11px] font-medium">
                {(pairingStage === "ready" || pairingStage === "connecting") && (
                  <span className="relative flex h-2 w-2">
                    <span className="animate-ping absolute inline-flex h-full w-full rounded-full bg-primary opacity-60" />
                    <span className="relative inline-flex rounded-full h-2 w-2 bg-primary" />
                  </span>
                )}
                {pairingStage === "pairing" && <Loader2 size={12} className="animate-spin text-primary" />}
                {pairingStage === "success" && <CheckCircle2 size={13} className="text-emerald-500" />}
                {pairingStage === "error" && <AlertCircle size={13} className="text-destructive" />}

                <span
                  className={
                    pairingStage === "error"
                      ? "text-destructive"
                      : pairingStage === "success"
                      ? "text-emerald-500"
                      : "text-muted-foreground"
                  }
                >
                  {statusMessage}
                </span>
              </div>

              {/* Payload details badge */}
              <div className="flex items-center gap-3 text-[10px] text-muted-foreground bg-secondary/50 px-3 py-1 rounded-lg font-mono">
                <span>Service: <strong className="text-foreground">{serviceName}</strong></span>
                <span>•</span>
                <span>Code: <strong className="text-foreground">{password}</strong></span>
              </div>
            </div>

            {/* Footer Buttons */}
            <div className="px-5 py-3 border-t border-border bg-secondary/20 flex items-center justify-between">
              <button
                onClick={generateNewQR}
                className="flex items-center gap-1.5 text-[11px] text-muted-foreground hover:text-foreground transition-colors font-medium"
              >
                <RefreshCw size={12} />
                <span>New QR Code</span>
              </button>

              <button
                onClick={onClose}
                className="px-4 py-1.5 rounded-lg bg-secondary hover:bg-secondary/80 text-[11px] font-semibold text-foreground transition-colors"
              >
                Close
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};

export default QRCodeModal;
