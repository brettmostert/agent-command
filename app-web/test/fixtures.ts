import type { Group, Session, Workspace } from "../src/lib/wire.gen";

export const session = (id: string, more: Partial<Session> = {}): Session => ({
  type: "session", id, name: id, cwd: "/w/" + id, status: "done", kind: "hosted", harness_kind: "claude", harness_name: "Claude", workspace_id: "local", ...more,
});
export const group = (id: string, more: Partial<Group> = {}): Group => ({ type: "group", id, name: id, kind: "group", workspace_id: "local", ...more });
export const workspace = (id: string, more: Partial<Workspace> = {}): Workspace => ({ type: "workspace", id, name: id, ...more });
export const local = workspace("local", { name: "Mac", default: true });
