# Network

On the bar: what comes and goes a second. Flyout: a graph of the last 2 minutes, the two rates, the connection used and
the others there are. Middle button: bytes or bits.

Options: `network.units`, `network.dimBelow`.

Asks Windows what it knows (nothing is sent), every 2 s and only while it's seen. That's `quartz_widget::private`, so it
doesn't build as a DLL.

`QUARTZ_NETWORK=<json file>` stands in on the flyout, for tests.
