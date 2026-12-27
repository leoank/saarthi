seed()

step("1. oppy at a hub of 0.30.3")
switch_oppy("new"); resumes("oppy"); kept("before"); checks("oppy first"); trust()

step("2. ghost001's node too")
switch_ghost("its node", "nodeNew", "old", "new"); resumes("ghost001"); kept("before"); checks("both nodes"); trust()
code, out = cli("quotas", which="new")
ok("what is new is refused in words", code != 0 and "older" in out, out)

step("3. a day later the hub, with two waiting and one at work")
requests_outlive_the_hub(lambda: switch_ghost("the hub", "bothNew", "new", "new"))
kept("before"); checks("the hub last"); trust(); files()

step("4. the hub alone back, and there again")
hub_back(lambda: switch_ghost("the hub back", "nodeNew", "old", "new")); kept("before"); checks("the hub back")
hub_again(lambda: switch_ghost("the hub again", "bothNew", "new", "new")); kept("before"); checks("the hub again")
