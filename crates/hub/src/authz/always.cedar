// The hub's own rule, which holds beside whatever policies there are (ADR-0109, 10): any program of a machine's user can
// use the machine's client, an agent too. So one that an invite of a machine made does no admin work and invites
// nobody. A client from the token file or added on this page is none of those.
@id("a-machines-client")
forbid (
  principal is Saarthi::Client,
  action in [Saarthi::Action::"admin", Saarthi::Action::"ManageClients"],
  resource
)
when { principal.kind == "machine" };
