---- MODULE Sync ----
EXTENDS Naturals, Integers, Sequences, FiniteSets, Bags, TLC, Reals,
        Randomization, RealTime, Toolbox, Peers, Queues, Channels, Messages
Bus == INSTANCE Delivery
CanSend == Bus!Accepts(Payload) /\ LinkEnabled /\ Backlog < Cardinality(PeerIds)
====
