// The hub's own rule, which holds beside whatever policies there are (ADR-0109, 10): any program of a machine's user can
// use the machine's client, an agent too. So one that an invite of a machine made does no admin work, invites
// nobody and trusts no folder (ADR-0114). A client from the token file or added on this page is none of those.
@id("a-machines-client")
forbid (
  principal is Saarthi::Client,
  action in [Saarthi::Action::"admin", Saarthi::Action::"ManageClients", Saarthi::Action::"TrustFolder"],
  resource
)
when { principal.kind == "machine" };

// Whoever was offboarded is in no role. What they had is still in their name, and so are the sessions of theirs that run and
// the apps that act for them: nothing is allowed for their sake any more.
@id("the-offboarded")
forbid (principal, action, resource)
when {
  (principal is Saarthi::Person || principal is Saarthi::Client) &&
  !(principal in Saarthi::Role::"admin" || principal in Saarthi::Role::"member" || principal in Saarthi::Role::"monitor")
};

// A session in a sandbox starts others in its own directory alone, which its own machine judges.
@id("a-boxed-session")
forbid (principal is Saarthi::Session, action == Saarthi::Action::"Spawn", resource is Saarthi::Node)
when { principal.profile.sandboxed && resource != principal.node };

// An app that was revoked, for the sessions of its that run on.
@id("the-revoked-app")
forbid (principal is Saarthi::App, action, resource)
unless { principal.lives };
