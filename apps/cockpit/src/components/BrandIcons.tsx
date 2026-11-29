import type { AgentKind } from "../types";

export function ClaudeIcon({ size = 15 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M12 2.5v5.2M12 16.3v5.2M4.3 6.2l4.5 2.6M15.2 15.2l4.5 2.6M4.3 17.8l4.5-2.6M15.2 8.8l4.5-2.6M2.5 12h5.2M16.3 12h5.2M6.8 4l2.7 4.4M14.5 15.6l2.7 4.4M17.2 4l-2.7 4.4M9.5 15.6 6.8 20"
        stroke="#D97757"
        strokeWidth="2.2"
        strokeLinecap="round"
      />
    </svg>
  );
}

export function GeminiIcon({ size = 15 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M12 2C12.7 7.6 16.4 11.3 22 12C16.4 12.7 12.7 16.4 12 22C11.3 16.4 7.6 12.7 2 12C7.6 11.3 11.3 7.6 12 2Z"
        fill="#3186FF"
      />
    </svg>
  );
}

export function CodexIcon({ size = 15 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M12 3.2a4.4 4.4 0 0 1 3.8 2.2l3.8 2.2a4.4 4.4 0 0 1 1.6 6l-1.9 3.3a4.4 4.4 0 0 1-5.8 1.9L12 21l-1.5-2.2a4.4 4.4 0 0 1-5.8-1.9L2.8 13.6a4.4 4.4 0 0 1 1.6-6l3.8-2.2A4.4 4.4 0 0 1 12 3.2Z"
        stroke="#10A37F"
        strokeWidth="1.9"
      />
      <circle cx="12" cy="12" r="3.1" stroke="#10A37F" strokeWidth="1.8" />
    </svg>
  );
}

export function AgentBrandIcon({ agent, size = 15 }: { agent: AgentKind; size?: number }) {
  if (agent === "claude") return <ClaudeIcon size={size} />;
  if (agent === "gemini") return <GeminiIcon size={size} />;
  return <CodexIcon size={size} />;
}

export const AGENT_BRAND: Record<
  AgentKind,
  { label: string; color: string; softBg: string }
> = {
  claude: {
    label: "Claude",
    color: "var(--color-brand-claude)",
    softBg: "var(--color-brand-claude-soft)",
  },
  gemini: {
    label: "Gemini",
    color: "var(--color-brand-gemini)",
    softBg: "var(--color-brand-gemini-soft)",
  },
  codex: {
    label: "Codex",
    color: "var(--color-brand-codex)",
    softBg: "var(--color-brand-codex-soft)",
  },
};
