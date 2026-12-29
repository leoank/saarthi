// The hub's default policies (ADR-0081): the bootstrap set it starts with. Every client in
// the client-token file is a device of the owner, who is an admin, and every node and
// Claude account is the owner's, so these allow what a client token always could.

// An admin (and their devices) may do anything a person can, but act as another.
@id("admin")
permit (principal in Saarthi::Role::"admin", action, resource)
unless { action == Saarthi::Action::"ActAsPerson" };

// A prompt that runs in the shell at once or writes settings is taken from the person whose session it is: not from an admin
// for somebody else's, from no app and from no agent (ADR-0120).
@id("own-commands")
permit (principal, action == Saarthi::Action::"ActAsPerson", resource is Saarthi::Session)
when { principal in resource.owner };

// Everyone's own: sessions they own, their nodes and the nodes shared with them, their
// accounts and those shared with them. `principal in X` holds for a person and their devices.
@id("member-sessions")
permit (
  principal,
  action in [Saarthi::Action::"read", Saarthi::Action::"operate"],
  resource is Saarthi::Session
)
when { principal in resource.owner };

@id("member-nodes-view")
permit (
  principal,
  action in [Saarthi::Action::"ViewNode", Saarthi::Action::"GetHealth"],
  resource is Saarthi::Node
)
when { principal in resource.owner || principal in resource.shared_with };

@id("member-nodes-own")
permit (
  principal,
  action in [Saarthi::Action::"SetKeepAwake", Saarthi::Action::"ServiceRequest", Saarthi::Action::"shell"],
  resource is Saarthi::Node
)
when { principal in resource.owner };

@id("member-shells")
permit (principal, action == Saarthi::Action::"KillShell", resource is Saarthi::Shell)
when { principal in resource.node.owner };

// What a session asks and that it is done rings for whom it is for, and for its app. An admin and a monitor may read
// everybody's, and are not called by it.
@id("notify-own")
forbid (principal, action == Saarthi::Action::"Notify", resource is Saarthi::Session)
unless { principal is Saarthi::App || principal in resource.owner };

// A spawn on a node of theirs or shared with them, with a profile of that node, under an
// account of theirs or shared with them; the node's own login only on their own node.
@id("member-spawn")
permit (principal, action == Saarthi::Action::"Spawn", resource is Saarthi::Node)
when {
  (principal in resource.owner || principal in resource.shared_with) &&
  context.profile.node == resource &&
  (if context has account
   then principal in context.account.owner || principal in context.account.shared_with
   else principal in resource.owner)
};

// And what they give it beside their settings.
@id("member-beside")
permit (
  principal,
  action in [
    Saarthi::Action::"AddSystemPrompt",
    Saarthi::Action::"AllowTools",
    Saarthi::Action::"ForbidTools",
    Saarthi::Action::"LendVariables",
    Saarthi::Action::"LendServers"
  ],
  resource is Saarthi::Node
)
when { principal in resource.owner || principal in resource.shared_with };

// One is gone on with only under an account that whoever does it may run under, or the machine's own login on their own
// machine. `operate` on the session is not enough: it may have run under an account that they had then.
@id("member-resume")
forbid (principal, action == Saarthi::Action::"Resume", resource)
unless {
  principal is Saarthi::App ||
  principal is Saarthi::Session ||
  principal in Saarthi::Role::"admin" ||
  (if context has account
   then principal in context.account.owner || principal in context.account.shared_with
   else principal in resource.node.owner)
};

// A session moves only to an account its mover may run under (ADR-0086): their own or one
// shared with them; an app's, one of its grant. `operate` on the session is not enough.
@id("switch-account-member")
forbid (principal, action == Saarthi::Action::"SwitchAccount", resource)
unless {
  principal is Saarthi::App ||
  principal in Saarthi::Role::"admin" ||
  (context has account &&
   (principal in context.account.owner || principal in context.account.shared_with))
};

@id("member-accounts")
permit (principal, action == Saarthi::Action::"ViewAccount", resource is Saarthi::Account)
when { principal in resource.owner || principal in resource.shared_with };

@id("member-accounts-manage")
permit (
  principal,
  action in [Saarthi::Action::"SetAccountExpiry", Saarthi::Action::"SetAccountModel"],
  resource is Saarthi::Account
)
when { principal in resource.owner };

// Its sessions' requests go through under it, whatever machine they run on.
@id("member-use")
permit (principal is Saarthi::Person, action == Saarthi::Action::"UseAccount", resource is Saarthi::Account)
when { principal == resource.owner || resource.shared_with.contains(principal) };

// Who may give it away may say to whom and how much.
@id("member-share")
permit (
  principal,
  action in [Saarthi::Action::"ShareAccount", Saarthi::Action::"ManageQuotas"],
  resource is Saarthi::Account
)
when { principal in resource.owner };

@id("member-default-account")
permit (principal, action == Saarthi::Action::"SetDefaultAccount", resource is Saarthi::Node)
when {
  principal in resource.owner &&
  (if context has account
   then principal in context.account.owner || principal in context.account.shared_with
   else true)
};

// What a folder on their machine has a session run there. Whoever it is shared with starts sessions on it, and its owner's
// would follow what they trusted.
@id("member-trust")
permit (principal, action == Saarthi::Action::"TrustFolder", resource is Saarthi::Node)
when { principal in resource.owner };

// A person adds and revokes their own devices and apps.
@id("member-clients")
permit (principal, action == Saarthi::Action::"ManageClients", resource is Saarthi::Person)
when { principal in resource };

// A monitor reads everything a client can list and nothing else.
@id("monitor")
permit (principal in Saarthi::Role::"monitor", action in Saarthi::Action::"read", resource);

// An app: the sessions it launched and those that they did, and spawns within its grant, always under a granted
// account. Its owner is asked as well, each time: what they have not, it has not. No terminal unless granted, never the hub's admin or an account's settings.
@id("app-sessions")
permit (
  principal is Saarthi::App,
  action in [Saarthi::Action::"read", Saarthi::Action::"operate"],
  resource is Saarthi::Session
)
when { resource has app && resource.app == principal };

@id("app-resume-account")
forbid (principal is Saarthi::App, action == Saarthi::Action::"Resume", resource)
unless {
  if context has account
  then principal.grant.accounts.contains(context.account)
  else resource.node has app && resource.node.app == principal
};

@id("app-switch-account")
forbid (principal is Saarthi::App, action == Saarthi::Action::"SwitchAccount", resource)
unless { context has account && principal.grant.accounts.contains(context.account) };

@id("app-nodes")
permit (
  principal is Saarthi::App,
  action in [Saarthi::Action::"ViewNode", Saarthi::Action::"GetHealth"],
  resource is Saarthi::Node
)
when { principal.grant.nodes.contains(resource) };

@id("app-spawn")
permit (principal is Saarthi::App, action == Saarthi::Action::"Spawn", resource is Saarthi::Node)
when {
  principal.grant.nodes.contains(resource) &&
  principal.grant.profiles.contains(context.profile) &&
  context.profile.node == resource &&
  context has account && principal.grant.accounts.contains(context.account)
};

// On a node of its own it starts what it likes under its accounts, or as that machine's user: that is where the app runs.
@id("app-own-node")
permit (
  principal is Saarthi::App,
  action in [Saarthi::Action::"ViewNode", Saarthi::Action::"GetHealth"],
  resource is Saarthi::Node
)
when { resource has app && resource.app == principal };

@id("app-own-node-spawn")
permit (principal is Saarthi::App, action == Saarthi::Action::"Spawn", resource is Saarthi::Node)
when {
  resource has app && resource.app == principal &&
  context.profile.node == resource &&
  (if context has account then principal.grant.accounts.contains(context.account) else true)
};

@id("app-accounts")
permit (principal is Saarthi::App, action == Saarthi::Action::"ViewAccount", resource is Saarthi::Account)
when { principal.grant.accounts.contains(resource) };

@id("app-terminal")
permit (principal is Saarthi::App, action in [Saarthi::Action::"Terminal", Saarthi::Action::"ListShells", Saarthi::Action::"Exec"], resource is Saarthi::Node)
when { principal.grant.terminal && principal.grant.nodes.contains(resource) };

@id("app-kill-shell")
permit (principal is Saarthi::App, action == Saarthi::Action::"KillShell", resource is Saarthi::Shell)
when { principal.grant.terminal && principal.grant.nodes.contains(resource.node) };

@id("app-bounds")
permit (
  principal is Saarthi::App,
  action in [Saarthi::Action::"AddSystemPrompt", Saarthi::Action::"AllowTools", Saarthi::Action::"ForbidTools"],
  resource is Saarthi::Node
)
when { principal.grant.bounds && (principal.grant.nodes.contains(resource) || (resource has app && resource.app == principal)) };

@id("app-extras")
permit (
  principal is Saarthi::App,
  action in [Saarthi::Action::"LendVariables", Saarthi::Action::"LendServers"],
  resource is Saarthi::Node
)
when { principal.grant.extras && (principal.grant.nodes.contains(resource) || (resource has app && resource.app == principal)) };

// A session reads itself and all below it, and labels them.
@id("session-reads")
permit (principal is Saarthi::Session, action in Saarthi::Action::"read", resource is Saarthi::Session)
when { resource in principal };

@id("session-labels")
permit (principal is Saarthi::Session, action == Saarthi::Action::"SetLabels", resource is Saarthi::Session)
when { resource in principal };

// It steers those below it and not itself. It answers no request, of its own or of theirs: those are for people.
@id("session-steers")
permit (
  principal is Saarthi::Session,
  action in [
    Saarthi::Action::"Prompt",
    Saarthi::Action::"Interrupt",
    Saarthi::Action::"Unqueue",
    Saarthi::Action::"StopTask",
    Saarthi::Action::"Kill"
  ],
  resource is Saarthi::Session
)
when { resource in principal && resource != principal };

// Of itself it is a fork that this lets it make: one that runs is not resumed.
@id("session-resumes")
permit (principal is Saarthi::Session, action == Saarthi::Action::"Resume", resource is Saarthi::Session)
when {
  resource in principal &&
  (if principal has account then context has account && context.account == principal.account else !(context has account)) &&
  (if context has live then context.live < 8 else true)
};

// One that only plans has nothing changed by the hand of another that it started: it gives work to such as only plan too.
@id("session-plans")
forbid (
  principal is Saarthi::Session,
  action in [Saarthi::Action::"Prompt", Saarthi::Action::"Resume"],
  resource is Saarthi::Session
)
when { principal.only_plans && !resource.only_plans };

// It starts another as it is itself: on its machine, in its profile, its mode and its account, and not without end.
@id("session-spawns")
permit (principal is Saarthi::Session, action == Saarthi::Action::"Spawn", resource is Saarthi::Node)
when {
  resource == principal.node && context.profile == principal.profile && context.mode == principal.mode &&
  (if principal has account then context has account && context.account == principal.account else !(context has account)) &&
  context.depth <= 3 && context.live < 8
};

// What it adds can only hold the other to less.
@id("session-bounds")
permit (principal is Saarthi::Session, action in [Saarthi::Action::"AddSystemPrompt", Saarthi::Action::"ForbidTools"], resource is Saarthi::Node)
when { resource == principal.node };

@id("session-node")
permit (principal is Saarthi::Session, action == Saarthi::Action::"ViewNode", resource is Saarthi::Node)
when { resource == principal.node };

// What a node may ask of the hub. A node embedded in an app gets only the app's accounts;
// another node its owner's and those shared with its owner.
@id("node-accounts")
permit (
  principal is Saarthi::Node,
  action in [Saarthi::Action::"GetAccount", Saarthi::Action::"UseAccount"],
  resource is Saarthi::Account
)
when {
  if principal has app
  then principal.app.grant.accounts.contains(resource)
  else principal.owner == resource.owner || resource.shared_with.contains(principal.owner)
};

@id("node-transcripts")
permit (principal is Saarthi::Node, action == Saarthi::Action::"GetTranscript", resource is Saarthi::Session)
when { resource.node == principal };

@id("node-report")
permit (principal is Saarthi::Node, action == Saarthi::Action::"ReportSession", resource is Saarthi::Session)
when { resource.node == principal };

// Whoever has a role makes rules that label their own sessions, and sees those.
@id("own-label-rules")
permit (principal, action == Saarthi::Action::"ManageOwnLabelRules", resource is Saarthi::Hub)
when { principal in Saarthi::Role::"member" || principal in Saarthi::Role::"monitor" };

// Every principal holds its own push registration and notification stream.
@id("own-notifications")
permit (
  principal,
  action in [Saarthi::Action::"RegisterPush", Saarthi::Action::"Notifications"],
  resource is Saarthi::Hub
);
