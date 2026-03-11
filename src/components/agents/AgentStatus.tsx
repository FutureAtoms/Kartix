import { useAgentStore, type AgentInfo } from "../../stores/agentStore";

function statusBadge(agent: AgentInfo) {
  const baseClasses = "inline-block w-2 h-2 rounded-full mr-1.5";

  switch (agent.status) {
    case "detected":
      return (
        <span
          className={baseClasses}
          style={{ backgroundColor: "var(--success)" }}
          title="Installed"
        />
      );
    case "detected_warn":
      return (
        <span
          className={baseClasses}
          style={{ backgroundColor: "var(--warning)" }}
          title="Installed (check version)"
        />
      );
    case "version_bad":
      return (
        <span
          className={baseClasses}
          style={{ backgroundColor: "var(--error)" }}
          title="Bad version"
        />
      );
    case "version_old":
      return (
        <span
          className={baseClasses}
          style={{ backgroundColor: "var(--warning)" }}
          title="Version too old"
        />
      );
    case "checking":
      return (
        <span
          className={baseClasses}
          style={{ backgroundColor: "var(--warning)" }}
          title="Checking..."
        />
      );
    case "not_found":
      return (
        <span
          className={baseClasses}
          style={{ backgroundColor: "var(--error)" }}
          title="Not found"
        />
      );
  }
}

function authLabel(authStatus: AgentInfo["authStatus"]) {
  switch (authStatus) {
    case "authenticated":
      return (
        <span className="text-[11px]" style={{ color: "var(--success)" }}>
          Signed In
        </span>
      );
    case "unauthenticated":
      return (
        <span className="text-[11px]" style={{ color: "var(--warning)" }}>
          Sign-In Required
        </span>
      );
    case "unknown":
      return (
        <span
          className="text-[11px]"
          style={{ color: "var(--text-secondary)" }}
        >
          Auth Unknown
        </span>
      );
  }
}

export default function AgentStatus() {
  const agents = useAgentStore((s) => s.agents);

  if (agents.length === 0) {
    return (
      <div
        className="px-3 py-2 text-xs"
        style={{ color: "var(--text-secondary)" }}
      >
        No agents configured
      </div>
    );
  }

  return (
    <div className="px-3 py-2">
      <div
        className="text-[11px] uppercase tracking-wider mb-2"
        style={{ color: "var(--text-secondary)" }}
      >
        Agents
      </div>
      <ul className="space-y-1.5">
        {agents.map((agent) => (
          <li
            key={agent.id}
            className="flex items-center justify-between text-xs"
          >
            <span className="flex items-center">
              {statusBadge(agent)}
              <span style={{ color: "var(--text-primary)" }}>{agent.name}</span>
              {agent.version && (
                <span
                  className="ml-1"
                  style={{ color: "var(--text-secondary)" }}
                >
                  v{agent.version}
                </span>
              )}
            </span>
            {authLabel(agent.authStatus)}
          </li>
        ))}
      </ul>
    </div>
  );
}
