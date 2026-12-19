// Made by scripts/gen-wire.mjs from the op catalog (internal/catalog). Don't edit it: npm run types.

export interface Folder {
  name: string;
  path: string;
  hidden?: boolean;
}

export interface FolderList {
  path?: string;
  parent?: string;
  home: string;
  folders: Folder[];
  files?: Folder[];
  repo?: string;
}

export interface FolderPath {
  path: string;
  hidden?: boolean;
  files?: boolean;
  exts?: string[];
}

export interface ApiHarness {
  id: string;
  name: string;
  kind: string;
  title: string;
  installed: boolean;
}

export interface ApiHarnesses {
  harnesses: ApiHarness[];
  default?: string;
  terminal: boolean;
}

export interface Problem {
  line?: number;
  message: string;
}

export interface Spec {
  key: string;
  type: string;
  default: unknown;
  choices?: string[];
  suggestions?: string[];
  min?: number;
  max?: number;
  description: string;
  where: string;
  runs_code?: boolean;
  read_only?: boolean;
}

export interface FanOut {
  prompt: string;
  dir: string;
  worktree?: boolean;
  worktree_folder?: string;
  runs?: CoreFanOutRun[];
}

export interface CoreFanOutRun {
  session_id: string;
  harness_id?: string;
  harness_kind?: string;
  settings?: Record<string, string[]>;
}

export interface InboxItem {
  id: number;
  session_id: string;
  kind: string;
  text: string;
  options?: string[];
  multipart?: boolean;
  at?: string;
  read: boolean;
  state: string;
  handled_at?: string;
  answer?: string;
  host?: string;
}

export interface Job {
  id: string;
  version?: string;
  name: string;
  description?: string;
  group_id?: string;
  workspace_id?: string;
  harness_id?: string;
  schedule: string;
  prompt?: string;
  prompt_file?: string;
  where: string;
  cwd?: string;
  auto_archive?: boolean;
  settings?: Record<string, string[]>;
  run_missed?: boolean;
  wake?: boolean;
  cron?: string;
  once?: string;
  words?: string;
  summary?: string;
  paused?: boolean;
  created_at?: string;
  updated_at?: string;
  last_due?: string;
  next_run?: string;
  last_run?: JobRun;
  form?: Form;
}

export interface JobRun {
  id: number;
  job_id: string;
  due?: string;
  at?: string;
  result: string;
  session_id?: string;
  detail?: string;
}

export interface Link {
  name?: string;
  url: string;
}

export interface Subagent {
  id: string;
  description?: string;
  type?: string;
  status: string;
  started_at?: string;
  tool_id?: string;
}

export interface ChangedFile {
  path: string;
  old_path?: string;
  status: string;
  untracked?: boolean;
  uncommitted?: boolean;
  added: number;
  removed: number;
  binary?: boolean;
  hunks?: Hunk[];
  truncated?: boolean;
}

export interface DiffLine {
  kind: string;
  old?: number;
  new?: number;
  text: string;
  uncommitted?: boolean;
}

export interface Hunk {
  header: string;
  lines: DiffLine[];
}

export interface Worktree {
  path: string;
  branch?: string;
  current?: boolean;
}

export interface Setting {
  key: string;
  label: string;
  help?: string;
  kind: string;
  choices?: string[];
  flag: string;
}

export interface Attention {
  rank: number;
  reason: string;
  since?: string;
}

export interface Client {
  id: string;
  kind: string;
  device?: string;
  caps?: string[];
  on_host?: boolean;
  presence: string;
  focus?: string;
  connected: boolean;
  first_seen?: string;
  last_seen?: string;
  last_active?: string;
}

export interface ClientHello {
  id: string;
  kind: string;
  device?: string;
  caps?: string[];
  on_host?: boolean;
}

export interface ClientPresence {
  presence: string;
  focus?: string;
}

export interface ClientProfile {
  notify?: string[];
  popup_opens?: string;
}

export interface ConfigSet {
  values: Record<string, unknown>;
  versions?: Record<string, string>;
}

export interface ConfigState {
  path: string;
  settings: Spec[];
  values: Record<string, unknown>;
  versions: Record<string, string>;
  problem?: Problem;
}

export interface DeviceFeatures {
  speech: boolean;
  editor: boolean;
}

export interface Diff {
  id: string;
  root: string;
  branch: string;
  base: string;
  worktrees?: Worktree[];
  files: ChangedFile[];
  truncated?: boolean;
}

export interface DiffRequest {
  host?: string;
  id: string;
  worktree?: string;
  path?: string;
}

export interface DoctorCheck {
  section: string;
  status: string;
  text: string;
  fix?: string;
}

export interface DoctorReport {
  checks: DoctorCheck[];
}

export interface EditorOpen {
  id?: string;
  path?: string;
  in?: string;
  line?: number;
  column?: number;
}

export interface Event {
  rev: number;
  type: string;
  entity?: string;
  host?: string;
  id?: string;
  data?: unknown;
  snapshot?: Snapshot;
}

export interface ExplainRequest {
  host?: string;
  id: string;
  worktree?: string;
  path: string;
  lines?: DiffLine[];
}

export interface FanOutAddRequest {
  group_id: string;
  runs: FanOutRun[];
}

export interface FanOutFailure {
  harness: string;
  error: string;
}

export interface FanOutNewRequest {
  name?: string;
  prompt: string;
  dir?: string;
  worktree?: boolean;
  worktree_folder?: string;
  group_id?: string;
  workspace_id?: string;
  runs?: FanOutRun[];
  sessions?: string[];
}

export interface FanOutResult {
  group: Group;
  sessions: Session[];
  failed?: FanOutFailure[];
}

export interface FanOutRun {
  harness_id?: string;
  harness_kind?: string;
  settings?: Record<string, string[]>;
}

export interface Features {
  host: HostFeatures;
  device: DeviceFeatures;
}

export interface Group {
  id: string;
  type: string;
  name: string;
  color?: string;
  order?: number;
  path?: string;
  parent?: string;
  workspace_id?: string;
  job_id?: string;
  worktree_setup?: string;
  kind: string;
  fanout?: FanOut;
  created_at?: string;
  archived_at?: string;
  host?: string;
}

export interface Harness {
  type: string;
  id: string;
  host?: string;
  name: string;
  kind: string;
  title: string;
  icon: string;
  order: number;
  installed: boolean;
  command?: string;
  settings?: Record<string, string[]>;
  args?: string[];
  fanout_settings?: Record<string, string[]>;
  config_dir?: string;
  folder?: string;
}

export interface HarnessRef {
  id: string;
  kind?: string;
}

export interface HarnessSave {
  id?: string;
  kind?: string;
  name?: string;
  command?: string;
  settings?: Record<string, string[]>;
  args?: string[];
  config_dir?: string;
  fanout_settings?: Record<string, string[]>;
}

export interface Harnesses {
  harnesses: Harness[];
  default?: string;
  terminal: boolean;
}

export interface Health {
  id: string;
  severity: string;
  title: string;
  detail?: string;
  fix?: HealthFix;
}

export interface HealthFix {
  op?: string;
  data?: Record<string, unknown>;
  command?: string[];
  step?: string;
  title?: string;
}

export interface HealthRef {
  client_id: string;
  id?: string;
}

export interface Hello {
  proto: number;
  proto_min?: number;
  proto_max?: number;
  version: string;
  pid?: number;
  ops?: string[];
  client?: ClientHello;
}

export interface HookContext {
  claude_pid?: number;
  host_session?: string;
}

export interface HookEvent {
  name: string;
  at?: string;
  payload: unknown;
  context: HookContext;
}

export interface HostFeatures {
  os: string;
  harness_kinds: string[];
  sessions: boolean;
  wake: boolean;
  hosting: boolean;
}

export interface InboxAnswer {
  host?: string;
  id: number;
  option?: number;
  text?: string;
}

export interface InboxPage {
  items: InboxItem[];
  next_cursor: string;
}

export interface InboxRequest {
  host?: string;
  session_id?: string;
  limit?: number;
  cursor?: string;
}

export interface InitResult {
  output: string;
  done: boolean;
}

export interface ItemTarget {
  host?: string;
  id: number;
}

export interface JobCheck {
  form?: Form;
  cron?: string;
  words?: string;
  summary?: string;
  next?: string[];
  errors?: Record<string, string>;
}

export interface JobCheckRequest {
  id: string;
  version?: string;
  name: string;
  description?: string;
  group_id?: string;
  workspace_id?: string;
  harness_id?: string;
  schedule: string;
  prompt?: string;
  prompt_file?: string;
  where: string;
  cwd?: string;
  auto_archive?: boolean;
  settings?: Record<string, string[]>;
  run_missed?: boolean;
  wake?: boolean;
  cron?: string;
  once?: string;
  words?: string;
  summary?: string;
  paused?: boolean;
  created_at?: string;
  updated_at?: string;
  last_due?: string;
  next_run?: string;
  last_run?: JobRun;
  form?: Form;
}

export interface JobRef {
  id?: string;
  paused?: boolean;
}

export interface JobRunPage {
  items: JobRun[];
  next_cursor: string;
}

export interface JobRunsRequest {
  id: string;
  limit?: number;
  cursor?: string;
}

export interface Keymap {
  client_id: string;
  kind?: string;
  device?: string;
  map: unknown;
}

export interface KeysRequest {
  client_id?: string;
}

export interface Layout {
  client_id?: string;
  json: string;
}

export interface Mutation {
  kind: string;
  targets?: Target[];
  items?: ItemTarget[];
  group_id?: string;
  text?: string;
  color?: string;
  path?: string;
  parent_id?: string;
  workspace_id?: string;
  description?: string;
  links?: Link[];
  flag?: boolean;
  set_id?: string;
  after?: string;
  before?: string;
  host?: string;
}

export interface NewRequest {
  group_id?: string;
  workspace_id?: string;
  cwd: string;
  harness_id?: string;
  harness_kind?: string;
  resume?: string;
  name?: string;
  description?: string;
  args?: string[];
  prompt?: string;
  show_in?: string;
  remote?: boolean;
  set_with?: string;
  parent?: string;
  worktree?: boolean;
  branch?: string;
}

export interface Notice {
  seq: number;
  session_id: string;
  kind: string;
  title?: string;
  body?: string;
  urgent?: boolean;
  sound?: string;
  host?: string;
  to?: string[];
}

export interface NoticeRef {
  id: number;
}

export interface PromptFile {
  path: string;
  text: string;
  exists: boolean;
}

export interface PromptFileRef {
  job_id?: string;
  cwd?: string;
  path?: string;
  text?: string;
}

export interface RemoteBrowse {
  host: string;
  sessions: Session[];
}

export interface RemoteCall {
  host: string;
  op: string;
  data?: unknown;
}

export interface RemoteCert {
  role: string;
  cert?: string;
  key?: string;
  default?: boolean;
}

export interface RemoteClient {
  name: string;
  fingerprint: string;
  in_config?: boolean;
  connections?: RemoteConnection[];
  scope?: string;
}

export interface RemoteConfigSet {
  host: string;
  values: Record<string, unknown>;
  versions?: Record<string, string>;
}

export interface RemoteConnection {
  id: string;
  name: string;
  fingerprint: string;
  common_name?: string;
  addr: string;
  version?: string;
  since?: string;
  sessions?: string[];
}

export interface RemoteDisconnected {
  closed: number;
}

export interface RemoteFolderRequest {
  host: string;
  path: string;
  hidden?: boolean;
}

export interface RemoteHost {
  version: string;
  name: string;
  address: string;
  fingerprint: string;
  cert?: string;
  tailnet?: boolean;
  state: string;
  error?: string;
  since?: string;
  retry_at?: string;
  our_fingerprint?: string;
  seen?: string;
  host_name?: string;
  host_version?: string;
  sessions: number;
  in_config?: boolean;
}

export interface RemoteHostEdit {
  host?: string;
  name?: string;
  address?: string;
  fingerprint?: string;
  cert?: string;
  version?: string;
}

export interface RemoteHostRef {
  host?: string;
  id?: string;
}

export interface RemoteIdentity {
  fingerprint: string;
  common_name: string;
  cert: string;
  key: string;
  used_for: string[];
  client?: RemoteIdentity;
  address?: string;
}

export interface RemoteNewRequest {
  host: string;
  dir: string;
  harness_id?: string;
  harness_kind?: string;
  name?: string;
  prompt?: string;
  args?: string[];
  group_id?: string;
  workspace_id?: string;
  resume?: string;
  set_with?: string;
  worktree?: boolean;
  branch?: string;
}

export interface RemoteRef {
  id?: string;
  client?: string;
  name?: string;
  fingerprint?: string;
  cert?: string;
  enabled?: boolean;
  scope?: string;
}

export interface RemoteRequest {
  id: string;
  fingerprint: string;
  common_name?: string;
  addr: string;
  first_seen?: string;
  last_seen?: string;
  count: number;
}

export interface RemoteStatus {
  enabled: boolean;
  listening: boolean;
  listen: string;
  address?: string;
  port?: number;
  configured_port: number;
  port_fallback: boolean;
  since?: string;
  error?: string;
  fingerprint?: string;
  name?: string;
  cert?: string;
  proto: number;
  authorized: number;
  connected: number;
  pending: number;
  tailnet?: string;
  attached?: Record<string, number>;
}

export interface ReportDetails {
  details: string;
}

export interface ReportPage {
  page_url: string;
  body: string;
  cut?: boolean;
}

export interface ReportRequest {
  kind: string;
  title?: string;
  body?: string;
}

export interface Result {
  host?: string;
  id: string;
  ok: boolean;
  code?: string;
  error?: string;
  note?: string;
}

export interface Results {
  results: Result[];
}

export interface Screen {
  id: string;
  text: string;
  lines: number;
  total: number;
}

export interface ScreenRequest {
  host?: string;
  id: string;
  lines?: number;
}

export interface Session {
  type: string;
  id: string;
  name: string;
  description?: string;
  group_id?: string;
  workspace_id?: string;
  parent?: string;
  order?: number;
  name_source?: string;
  cwd: string;
  claude_session_id?: string;
  claude_history?: string[];
  transcript_path?: string;
  subagents?: Subagent[];
  status: string;
  status_detail?: string;
  unseen?: boolean;
  kind: string;
  harness_kind: string;
  harness_id?: string;
  harness_name: string;
  pid?: number;
  remote?: boolean;
  host?: string;
  remote_id?: string;
  host_gone?: boolean;
  job_id?: string;
  worktree?: string;
  parent_session?: string;
  created_at?: string;
  last_event_at?: string;
  status_since?: string;
  archived_at?: string;
  attention?: Attention;
  agent?: string;
  display_name?: string;
  capabilities?: string[];
  branch?: string;
  agent_live?: boolean;
}

export interface SessionFile {
  host?: string;
  id: string;
  name?: string;
  path?: string;
  data: string;
}

export interface SessionFileSaved {
  path: string;
}

export interface SessionFilter {
  on?: string[];
  resumable?: boolean;
  harness?: string[];
  group?: string[];
  workspace?: string[];
  status?: string[];
  archived?: boolean;
}

export interface SessionListRequest {
  filter: SessionFilter;
  limit?: number;
  cursor?: string;
}

export interface SessionPage {
  items: Session[];
  next_cursor: string;
  unreached?: string[];
}

export interface SessionSet {
  type: string;
  id: string;
  parent: string;
  host?: string;
}

export interface Snapshot {
  sessions: Session[];
  groups: Group[];
  workspaces?: Workspace[];
  sets?: SessionSet[];
  others?: unknown[];
  notices?: Notice[];
  inbox?: InboxItem[];
  jobs?: Job[];
  wake?: WakeState;
  remote?: RemoteStatus;
  remote_hosts?: RemoteHost[];
  tailscale?: TailscaleStatus;
  harnesses?: Harness[];
  settings?: Record<string, unknown>;
  health?: Health[];
  dismissed?: string[];
  features?: Features;
  update?: Update;
  web?: WebStatus;
  speech?: SpeechState;
}

export interface SnapshotRequest {
  client_id?: string;
}

export interface SpeechSay {
  text: string;
}

export interface SpeechState {
  supported: boolean;
  enabled: boolean;
  installed: boolean;
  installing?: boolean;
  progress?: number;
  failure?: string;
  speaking?: boolean;
  voice?: string;
}

export interface Status {
  version: string;
  pid: number;
  sessions: number;
  events: number;
  remote_sessions?: number;
}

export interface SubscribeRequest {
  types?: string[];
  since?: number;
}

export interface TailscaleAdd {
  peer: string;
  name?: string;
}

export interface TailscalePeer {
  name: string;
  machine: string;
  dns_name?: string;
  address?: string;
  os?: string;
  online: boolean;
  known?: string;
}

export interface TailscaleStatus {
  enabled: boolean;
  state: string;
  auth_url?: string;
  login?: string;
  tailnet?: string;
  name?: string;
  dns_name?: string;
  addresses?: string[];
  key_expiry?: string;
  error?: string;
}

export interface TakeOverRequest {
  host?: string;
  from: string;
  into?: string;
  harness_id?: string;
  harness_kind?: string;
}

export interface Target {
  host?: string;
  id: string;
}

export interface ThemeFile {
  name: string;
  text: string;
}

export interface Themes {
  themes: ThemeFile[];
  config?: string;
}

export interface Transcript {
  id: string;
  conversation: string;
  entries: Entry[];
  next_cursor: string;
  end: number;
  subagents?: Subagent[];
}

export interface TranscriptRequest {
  host?: string;
  id: string;
  agent?: string;
  after?: number;
  limit?: number;
  cursor?: string;
}

export interface Update {
  current: string;
  latest?: string;
  url?: string;
}

export interface WakeAllow {
  on: boolean;
  all?: boolean;
}

export interface WakeRef {
  all: boolean;
}

export interface WakeState {
  allowed: boolean;
  all: boolean;
  next?: string;
  error?: string;
}

export interface WatchRequest {
  rev: number;
  wait_ms?: number;
}

export interface WatchResponse {
  rev: number;
}

export interface WebStatus {
  enabled: boolean;
  listening: boolean;
  port: number;
  url?: string;
  error?: string;
}

export interface Workspace {
  id: string;
  type: string;
  name: string;
  description?: string;
  path?: string;
  links?: Link[];
  worktree_setup?: string;
  default?: boolean;
  order?: number;
  created_at?: string;
  archived_at?: string;
  host?: string;
}

export interface Form {
  kind: string;
  every?: number;
  hour: number;
  minute: number;
  week_days?: number[];
  month_days?: number[];
  date?: string;
  cron?: string;
}

export interface Entry {
  seq: number;
  kind: string;
  time?: string;
  text?: string;
  tool?: string;
  tool_id?: string;
  summary?: string;
  input?: string;
  error?: boolean;
  cut?: boolean;
}

/** Each op's input and output. One with a kind goes as a mutation (mutate). */
export interface Ops {
  /** Says how the calling client is used now (active, idle, background) and the session it shows. The client must name itself in its hello. */
  "client.presence": { in: ClientPresence; out: unknown };
  /** Reads the calling client's notification profile: which notices it shows, and what opens its popup. */
  "client.profile": { in: undefined; out: ClientProfile };
  /** Changes the calling client's notification profile. */
  "client.profile.set": { in: ClientProfile; out: ClientProfile };
  /** Lists the clients that use this daemon: each one's kind, device, what it can do, and how it's used now. */
  "clients": { in: undefined; out: Client[] };
  /** Describes every setting (type, default, allowed values, host or device, whether it runs code) and returns the values in effect. */
  "config.get": { in: undefined; out: ConfigState };
  /** Changes settings by key, all or none, keeping config.toml's comments. Refused while config.toml has a mistake. */
  "config.set": { in: ConfigSet; out: ConfigState };
  /** Returns the checks acmd doctor makes: acmd itself, the agents and their hooks, the editor, the background service. */
  "doctor": { in: undefined; out: DoctorReport };
  /** Opens a session's folder, or a file at a line, in the editor chosen in Settings, on this machine. */
  "editor.open": { in: EditorOpen; out: unknown };
  /** Delivers an agent's hook event from `acmd hook`. */
  "event": { in: HookEvent; out: unknown };
  /** Runs a fan-out's prompt in more harnesses, adding a session to it for each. */
  "fanout.add": { in: FanOutAddRequest; out: FanOutResult };
  /** Makes a fan-out: one prompt run in several harnesses, a session each, from one folder, each in its own git worktree when the folder is in a repo. A run that can't start is said in failed; the others start. */
  "fanout.new": { in: FanOutNewRequest; out: FanOutResult };
  /** Lists a folder's subfolders here, and with files its Markdown and text files. */
  "folders.list": { in: FolderPath; out: FolderList };
  /** Makes a folder here. */
  "folders.mkdir": { in: FolderPath; out: Folder };
  /** Lists the folders of recent sessions here. */
  "folders.recent": { in: undefined; out: FolderList };
  /** Archives a group and its sessions. */
  "group.archive": { in: Mutation; out: unknown };
  /** Sets a group's color: a theme color, its bright version, a fixed color, or #RRGGBB. */
  "group.color": { in: Mutation; out: unknown };
  /** Creates a group in a workspace, with a name and a color; with a path, a folder (the path is made if it's missing). */
  "group.create": { in: Mutation; out: Group };
  /** Deletes a group, and archives its sessions. */
  "group.delete": { in: Mutation; out: unknown };
  /** Moves a group to just after or just before another one. */
  "group.move": { in: Mutation; out: unknown };
  /** Puts a group inside another, two levels deep, or (with no parent) at the top. */
  "group.nest": { in: Mutation; out: unknown };
  /** Makes a group a folder with a path, made if it's missing, or (with no path) a group again. */
  "group.path": { in: Mutation; out: unknown };
  /** Renames a group. */
  "group.rename": { in: Mutation; out: unknown };
  /** Sets a folder's worktree setup command: run in each new worktree made from it, before its agent starts. Empty for none. */
  "group.setup": { in: Mutation; out: unknown };
  /** Unarchives a group, and optionally its sessions, under a new name if one is given, in another workspace if one is given. */
  "group.unarchive": { in: Mutation; out: unknown };
  /** Moves a group, with the groups and sessions in it, to the top of another workspace on its host. */
  "group.workspace": { in: Mutation; out: unknown };
  /** Adds a harness: a kind, a name (letters and single spaces, unique ignoring case), and its settings. */
  "harness.add": { in: HarnessSave; out: Harness };
  /** Removes a harness, leaving its folder. Refused while a scheduled job uses it. */
  "harness.remove": { in: HarnessRef; out: unknown };
  /** Lists the settings a harness and its jobs take. */
  "harness.settings": { in: HarnessRef; out: Setting[] };
  /** Renames a harness or changes its settings; its sessions and jobs stay with it. */
  "harness.update": { in: HarnessSave; out: Harness };
  /** Lists the harnesses, each with its kind, an icon key and whether it's installed, and the default. */
  "harnesses": { in: undefined; out: Harnesses };
  /** Stops showing a warning to one client. */
  "health.dismiss": { in: HealthRef; out: string[] };
  /** Shows a client every warning it dismissed again. */
  "health.restore": { in: HealthRef; out: string[] };
  /** Exchanges protocol and binary versions. Sent first on every connection, in both directions. */
  "hello": { in: Hello; out: Hello };
  /** Lists Inbox items, newest first: one session's, or everyone's. */
  "inbox": { in: InboxRequest; out: InboxPage };
  /** Answers an Inbox item by typing into its session. */
  "inbox.answer": { in: InboxAnswer; out: unknown };
  /** Takes Inbox items out of the queue. */
  "inbox.dismiss": { in: Mutation; out: unknown };
  /** Marks Inbox items read or unread. */
  "inbox.read": { in: Mutation; out: unknown };
  /** Sets acmd up as acmd init does: the agents' hooks, the settings, and the login shell's environment. */
  "init": { in: undefined; out: InitResult };
  /** Checks a job without saving it: its schedule in words and its next runs. */
  "job.check": { in: JobCheckRequest; out: JobCheck };
  /** Deletes a scheduled job. */
  "job.delete": { in: JobRef; out: unknown };
  /** Pauses or resumes a scheduled job. */
  "job.pause": { in: JobRef; out: unknown };
  /** Reads a job's own prompt file, by job id, or a draft's Markdown or text file. */
  "job.prompt.read": { in: PromptFileRef; out: PromptFile };
  /** Writes a job's own prompt file, by job id, or a draft's Markdown or text file. */
  "job.prompt.write": { in: PromptFileRef; out: PromptFile };
  /** Runs a scheduled job now. */
  "job.run": { in: JobRef; out: JobRun };
  /** Lists a job's runs, newest first. */
  "job.runs": { in: JobRunsRequest; out: JobRunPage };
  /** Adds or edits a scheduled job. */
  "job.save": { in: Job; out: Job };
  /** Reads a client's keyboard shortcuts: the one named, or the desktop app's seen most recently. */
  "keys": { in: KeysRequest; out: Keymap };
  /** Registers the calling client's keyboard shortcuts, so acmd keys can list them. */
  "keys.set": { in: Record<string, unknown>; out: unknown };
  /** Returns a client's saved pane layout. */
  "layout": { in: Layout; out: Layout };
  /** Saves a client's pane layout. */
  "layout.set": { in: Layout; out: unknown };
  /** Starts a session in the background, in a folder, with a harness. */
  "new": { in: NewRequest; out: Session };
  /** Reads a recent notice by its id. */
  "notice.get": { in: NoticeRef; out: Notice };
  /** Checks that the daemon is alive. */
  "ping": { in: undefined; out: unknown };
  /** Authorizes a pending request's client. */
  "remote.approve": { in: RemoteRef; out: RemoteClient };
  /** Authorizes a client by its fingerprint, or by its cert file. */
  "remote.authorize": { in: RemoteRef; out: RemoteClient };
  /** Connects to a host and lists its own sessions, as it has them now. */
  "remote.browse": { in: RemoteHostRef; out: RemoteBrowse };
  /** Runs one of a host's ops on it, as acmd --host does. The host decides which ops a paired device may run: not admin ones, nor ones for its own machine only. */
  "remote.call": { in: RemoteCall; out: unknown };
  /** Uses a cert and key of your own for a role, once they're checked to belong together, or acmd's identity again. */
  "remote.cert": { in: RemoteCert; out: RemoteIdentity };
  /** Lists the authorized clients and their connections. */
  "remote.clients": { in: undefined; out: RemoteClient[] };
  /** Returns a host's settings: its host ones, not its device ones. */
  "remote.config.get": { in: RemoteHostRef; out: ConfigState };
  /** Changes a host's settings, all or none. Its device settings can't be changed from here. */
  "remote.config.set": { in: RemoteConfigSet; out: ConfigState };
  /** Drops a pending request. */
  "remote.deny": { in: RemoteRef; out: unknown };
  /** Drops a client's connections, or one connection. */
  "remote.disconnect": { in: RemoteRef; out: RemoteDisconnected };
  /** Lists a folder on a host. */
  "remote.folders.list": { in: RemoteFolderRequest; out: FolderList };
  /** Makes a folder on a host. */
  "remote.folders.mkdir": { in: RemoteFolderRequest; out: Folder };
  /** Lists a host's recent folders. */
  "remote.folders.recent": { in: RemoteHostRef; out: FolderList };
  /** Lists the harnesses a host can start. */
  "remote.harnesses": { in: RemoteHostRef; out: ApiHarnesses };
  /** Turns Hosting on or off. */
  "remote.hosting": { in: RemoteRef; out: RemoteStatus };
  /** Lists the known hosts and their connections. */
  "remote.hosts": { in: undefined; out: RemoteHost[] };
  /** Adds a known host. */
  "remote.hosts.add": { in: RemoteHostEdit; out: RemoteHost };
  /** Connects to a known host now, without waiting out the backoff: one you disconnected too. */
  "remote.hosts.connect": { in: RemoteHostRef; out: RemoteHost };
  /** Closes a known host's connection, and nothing dials it until it's connected again. Its sessions stay, offline. */
  "remote.hosts.disconnect": { in: RemoteHostRef; out: RemoteHost };
  /** Changes a known host. */
  "remote.hosts.edit": { in: RemoteHostEdit; out: RemoteHost };
  /** Forgets a known host, and the sessions added from it here. */
  "remote.hosts.remove": { in: RemoteHostRef; out: unknown };
  /** Returns this machine's identity: as a host, and as a client when that's another one. */
  "remote.identity": { in: undefined; out: RemoteIdentity };
  /** Makes a new identity and uses it. Every peer that trusts this machine must trust the new fingerprint. */
  "remote.identity.regenerate": { in: undefined; out: RemoteIdentity };
  /** Starts a session on a host, in its folder and group there, or resumes one of its agent sessions: it shows in the host's tree. */
  "remote.new": { in: RemoteNewRequest; out: Session };
  /** Reads config.toml again now, and applies the Hosting settings. */
  "remote.reload": { in: undefined; out: RemoteStatus };
  /** Renames an authorized client. It stays authorized and connected. */
  "remote.rename": { in: RemoteRef; out: RemoteClient };
  /** Lists requests from unknown clients waiting for approval. */
  "remote.requests": { in: undefined; out: RemoteRequest[] };
  /** Un-authorizes a client and drops its connections. */
  "remote.revoke": { in: RemoteRef; out: RemoteClient };
  /** Changes what an authorized client may do here: read, act or admin. */
  "remote.scope": { in: RemoteRef; out: RemoteClient };
  /** Returns Hosting's state: whether it's on, where it listens, and why not. */
  "remote.status": { in: undefined; out: RemoteStatus };
  /** Returns acmd's Tailscale node: whether it's on, signed in, and where to sign in. */
  "remote.tailscale": { in: undefined; out: TailscaleStatus };
  /** Adds one of your acmds on the tailnet as a known host, pinning the fingerprint it shows there. */
  "remote.tailscale.add": { in: TailscaleAdd; out: RemoteHost };
  /** Turns acmd's Tailscale node on or off. The first time, it waits for you to sign in at the link its status gives. */
  "remote.tailscale.enable": { in: RemoteRef; out: TailscaleStatus };
  /** Signs acmd's Tailscale node out of its tailnet. It then waits to sign in again. */
  "remote.tailscale.logout": { in: undefined; out: TailscaleStatus };
  /** Lists your other acmds on the tailnet: nodes named acmd-…, signed in as the same Tailscale user. */
  "remote.tailscale.peers": { in: undefined; out: TailscalePeer[] };
  /** Returns what a report adds about the host: its version, OS, and for a bug the end of its log, cleaned of secrets. */
  "report.details": { in: ReportRequest; out: ReportDetails };
  /** Makes the GitHub page for a report from its title and body, cleaned of secrets. */
  "report.page": { in: ReportRequest; out: ReportPage };
  /** Resumes a paused session. */
  "resume": { in: Mutation; out: Session };
  /** Archives sessions, stopping their agents. */
  "session.archive": { in: Mutation; out: Results };
  /** Attaches to a session's terminal: its output, then input and resizes, in a mode (stream, the only one now). */
  "session.attach": { in: undefined; out: unknown };
  /** Sets a session's description. */
  "session.describe": { in: Mutation; out: unknown };
  /** Returns what changed in the git repo a session's folder is in: the changed files with their counts, or with a path that one file's hunks. Compares with where the branch left the default branch, and marks the files and lines that aren't committed. With no default branch to compare with, it's what isn't committed. Only reads. */
  "session.diff": { in: DiffRequest; out: Diff };
  /** Asks a session's agent to explain a change in its folder, by typing a prompt into it: a file, or some lines of its diff. A busy agent queues it. Refused while the agent waits for an answer, or isn't running. */
  "session.explain": { in: ExplainRequest; out: unknown };
  /** Saves a file on a session's machine, for its agent to read, and returns its path there: what the web UI does with one dropped on a terminal. Data is at most 512 KiB a request; send the path back with the next part. The file is deleted with the session. */
  "session.file": { in: SessionFile; out: SessionFileSaved };
  /** Stops a session's agent and marks it finished. */
  "session.finish": { in: Mutation; out: unknown };
  /** Lists sessions, here and on the known hosts, the most recently active first, narrowed by a filter: where, resumable, harness, group, workspace, status, archived. Resumable adds the agents' own sessions acmd doesn't have, with no acmd id. A host that doesn't answer is named as unreached. */
  "session.list": { in: SessionListRequest; out: SessionPage };
  /** Moves sessions to a group, or (with no group) out of theirs, into a workspace's No group if one is given. A session in a group is in its group's workspace. */
  "session.move": { in: Mutation; out: Results };
  /** Deletes archived sessions for good, and an archived group each leaves empty. The agent's conversation is kept, so the session can still be resumed. */
  "session.purge": { in: Mutation; out: Results };
  /** Turns sessions' Remote switch on or off: whether clients of Hosting may see and use them. */
  "session.remote": { in: Mutation; out: Results };
  /** Renames sessions: the name for one, numbered ("api - 1", "api - 2") for several. */
  "session.rename": { in: Mutation; out: Results };
  /** Returns a session's screen and recent history as plain text: all of it, or its last lines. Sessions on this machine only, for now. */
  "session.screen": { in: ScreenRequest; out: Screen };
  /** Marks a session as seen: you've looked at it. */
  "session.seen": { in: Mutation; out: unknown };
  /** Continues a session's work in another one: a new session in a harness, started in its folder beside it, or one you have. The taker is told to read its transcript and what its harness and acmd kept, sum it up, and ask before it carries on. Both on one host. */
  "session.takeover": { in: TakeOverRequest; out: Session };
  /** Returns what a session's agent did, from its transcript: your prompts, its replies, and the tools it ran with what they returned. A page from the end, older pages with a cursor, or the entries after one, to follow it. Claude sessions only, for now. */
  "session.transcript": { in: TranscriptRequest; out: Transcript };
  /** Unarchives sessions, bringing back their group and workspace if they're archived; with a workspace, into its No group instead. */
  "session.unarchive": { in: Mutation; out: Results };
  /** Adds a session to a set, after one of its members or at the end. It moves to the set's group. */
  "set.add": { in: Mutation; out: unknown };
  /** Makes a set of sessions, in order. They move to the first one's group. */
  "set.create": { in: Mutation; out: SessionSet };
  /** Ends a set. Its sessions stay where they are, on their own. */
  "set.end": { in: Mutation; out: unknown };
  /** Takes a session out of its set. The set ends if one session is left. */
  "set.remove": { in: Mutation; out: unknown };
  /** Asks the daemon to exit, so a newer acmd can replace one left over from before an upgrade. */
  "shutdown": { in: undefined; out: unknown };
  /** Returns the sessions, groups, workspaces, view state, notices, Inbox, jobs, wake state, Remote state, settings, health, features and updates. A client id says which warnings it dismissed. */
  "snapshot": { in: SnapshotRequest; out: Snapshot };
  /** Sets speech up for the voice, in the background. */
  "speech.install": { in: undefined; out: SpeechState };
  /** Reads text aloud, and answers when it's done or stopped. */
  "speech.say": { in: SpeechSay; out: unknown };
  /** Says how speech stands here: there, on, set up, setting up, speaking. */
  "speech.status": { in: undefined; out: SpeechState };
  /** Stops reading aloud, whatever started it. */
  "speech.stop": { in: undefined; out: unknown };
  /** Returns counts of sessions and connections, for doctor and tests. */
  "status": { in: undefined; out: Status };
  /** Streams the daemon's state: a snapshot, then each entity added, updated (whole) or removed, with a revision. Resumes from a revision, or sends a new snapshot when too far behind. */
  "subscribe": { in: SubscribeRequest; out: Event };
  /** Reads this machine's own Ghostty themes and settings, as they're written, for a client that draws terminals itself. */
  "themes": { in: undefined; out: Themes };
  /** Lets acmd wake this machine for jobs, or stops it: adds or removes its sudoers rule, asking for the password in a dialog on this machine's screen. */
  "wake.allow": { in: WakeAllow; out: WakeState };
  /** Turns waking the host for jobs on or off, checking the sudoers rule again. */
  "wake.set": { in: WakeRef; out: WakeState };
  /** Waits until something changes, or a timeout passes. A view's heartbeat while it's open. */
  "watch": { in: WatchRequest; out: WatchResponse };
  /** Returns the web UI's state: whether it's on, its address, and why it isn't listening. */
  "web.status": { in: undefined; out: WebStatus };
  /** Archives a workspace, its groups and its sessions. */
  "workspace.archive": { in: Mutation; out: unknown };
  /** Creates a workspace, with a name, a description, links and a path (made if it's missing). */
  "workspace.create": { in: Mutation; out: Workspace };
  /** Sets a workspace's name, description, path and links, all of them. */
  "workspace.edit": { in: Mutation; out: unknown };
  /** Moves a workspace to just after or just before another one. */
  "workspace.move": { in: Mutation; out: unknown };
  /** Deletes an archived workspace with nothing left in it, for good. */
  "workspace.purge": { in: Mutation; out: unknown };
  /** Sets a workspace's worktree setup command: run in each new worktree made from inside it, unless its folder has its own. Empty for none. */
  "workspace.setup": { in: Mutation; out: unknown };
  /** Unarchives a workspace and the groups archived with it, and optionally its sessions, under a new name if one is given. */
  "workspace.unarchive": { in: Mutation; out: unknown };
}

export type OpName = keyof Ops;

/** The ops that are sent as a mutation's kind. */
export const MUTATIONS: ReadonlySet<string> = new Set([
  "group.archive",
  "group.color",
  "group.create",
  "group.delete",
  "group.move",
  "group.nest",
  "group.path",
  "group.rename",
  "group.setup",
  "group.unarchive",
  "group.workspace",
  "inbox.dismiss",
  "inbox.read",
  "session.archive",
  "session.describe",
  "session.finish",
  "session.move",
  "session.purge",
  "session.remote",
  "session.rename",
  "session.seen",
  "session.unarchive",
  "set.add",
  "set.create",
  "set.end",
  "set.remove",
  "workspace.archive",
  "workspace.create",
  "workspace.edit",
  "workspace.move",
  "workspace.purge",
  "workspace.setup",
  "workspace.unarchive",
]);

export const PROTO = 2;
