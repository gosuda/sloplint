---- MODULE Convert ----
ToDto(user, contact) == [name |-> user.name, age |-> user.age, email |-> contact.email, phone |-> user.phone]
Renamed(user) == [name |-> user.name, age |-> user.age, email |-> user.mail, phone |-> user.phone]
Nested(user) == [name |-> user.name, age |-> user.age, email |-> user.contact.email, phone |-> user.phone]
====
