import { useEffect, useState } from "react";
import type { Snapshot } from "@agent-hud/protocol";
import { toast } from "sonner";
import { Row, type SettingsPaneProps } from "../SettingsPrimitives";
import { LinkButton } from "../SettingsControls";

type PairStatus = {
  supported: boolean;
  paired: boolean;
  name?: string;
  projects?: [string, string][];
};

/** Durable access is opt-in, project-scoped, and separate from temporary grants. */
export function TrustedCoordinatorRow({
  snapshot,
  action,
}: {
  snapshot: Snapshot;
  action: SettingsPaneProps["action"];
}) {
  const [status, setStatus] = useState<PairStatus>();
  const [error, setError] = useState("");
  const [name, setName] = useState("");
  const [selected, setSelected] = useState<string[]>([]);
  const [pending, setPending] = useState(false);
  useEffect(() => {
    let active = true;
    void action("coordinator_owner", { action: "pair_status" })
      .then((result) => {
        if (active) {
          setStatus(result as PairStatus);
          setError("");
        }
      })
      .catch(() => {
        if (active) setError("Could not read pairing status");
      });
    return () => {
      active = false;
    };
  }, [action]);
  const projects = new Map<string, { source: string; project: string }>();
  for (const s of snapshot.sessions) {
    if (
      s.parentId ||
      s.archived ||
      !s.project ||
      ["unassigned", "~", "/", "\\"].includes(s.project)
    )
      continue;
    const key = JSON.stringify([s.source, s.project]);
    projects.set(key, { source: s.source, project: s.project });
  }
  const chosen = [...projects.entries()].filter(([key]) =>
    selected.includes(key),
  );
  const change = async (revoke: boolean) => {
    setPending(true);
    try {
      const result = await action(
        "coordinator_owner",
        revoke
          ? { action: "revoke_pair" }
          : {
              action: "pair",
              name: name.trim(),
              projects: chosen.map(([, project]) => project),
            },
      );
      setStatus(result as PairStatus);
      setError("");
      setSelected([]);
      toast.success(
        revoke ? "Trusted pairing revoked" : "Trusted coordinator paired",
      );
    } catch (failure) {
      toast.error(String(failure));
    } finally {
      setPending(false);
    }
  };
  if (!status?.supported) {
    return error ? (
      <Row title="Trusted coordinator pairing" subtitle={error}>
        <LinkButton
          tone="destructive"
          disabled={pending}
          onClick={() => void change(true)}
        >
          Revoke trusted pairing
        </LinkButton>
      </Row>
    ) : null;
  }
  return (
    <Row
      title="Trusted coordinator pairing (Windows, experimental)"
      subtitle="Pair once for selected agent/project groups, including future main sessions. Access persists across restarts until revoked. Trust only software running under your Windows account; this does not verify an assistant’s identity."
      detail={
        <>
          {status.paired && (
            <div>
              <p>Paired: {status.name}</p>
              {status.projects?.map(([source, project]) => (
                <div key={JSON.stringify([source, project])}>
                  {source}: {project}
                </div>
              ))}
              <p>
                Message activity appears in Agent HUD. No approval, steering, or
                session creation.
              </p>
            </div>
          )}
          <input
            aria-label="Trusted coordinator name"
            placeholder="Coordinator name"
            value={name}
            onChange={(event) => setName(event.target.value)}
            maxLength={32}
          />
          {[...projects.entries()].map(([key, project]) => (
            <div key={key}>
              <label>
                <input
                  type="checkbox"
                  checked={selected.includes(key)}
                  onChange={(event) =>
                    setSelected((old) =>
                      event.target.checked
                        ? [...old, key]
                        : old.filter((id) => id !== key),
                    )
                  }
                />{" "}
                {project.source}: {project.project}
              </label>
            </div>
          ))}
          <p>
            Credentials stay in Windows Credential Manager. No clipboard token
            or network listener.
          </p>
        </>
      }
    >
      <LinkButton
        disabled={
          pending ||
          !snapshot.settings.agentMessages ||
          !name.trim() ||
          chosen.length < 1 ||
          chosen.length > 8
        }
        onClick={() => void change(false)}
      >
        {status.paired ? "Replace trusted pairing" : "Pair selected projects"}
      </LinkButton>
      <LinkButton
        tone="destructive"
        disabled={pending || !status.paired}
        onClick={() => void change(true)}
      >
        Revoke trusted pairing
      </LinkButton>
    </Row>
  );
}
