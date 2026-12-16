---- MODULE Convert ----
ToDto(user) == [name |-> user.name, age |-> user.age,
                (* Contact fields *) email |-> user.email, phone |-> user.phone]
====
