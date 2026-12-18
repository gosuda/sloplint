---- MODULE Sync ----
EXTENDS Naturals, Integers, Sequences, FiniteSets, Bags, TLC, Reals,
        Randomization, RealTime, Toolbox, Peers, Queues, Channels, Messages
---- MODULE Policy ----
Enabled == TRUE
====
INSTANCE Policy
CanSend == LET Bus == INSTANCE Delivery
           IN Enabled /\ Bus!Accepts(Payload) /\ LinkEnabled /\ Backlog < Cardinality(PeerIds)
====
