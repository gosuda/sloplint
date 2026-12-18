structure User where
  name : String
  age : Nat
  email : String
  phone : String

structure UserDto where
  name : String
  age : Nat
  email : String
  phone : String

def toDto (user contact : User) : UserDto :=
  { name := user.name, age := user.age, email := contact.email, phone := user.phone }

def merge (old : UserDto) (user : User) : UserDto :=
  { old with name := user.name, age := user.age, email := user.email, phone := user.phone }

def change (user : User) : UserDto :=
  { name := user.name, age := user.age + 1, email := user.email, phone := user.phone }

structure Account where
  home : User
  work : User

def fromTwoProfiles (account : Account) : UserDto :=
  { name := account.home.name, age := account.home.age, email := account.work.email, phone := account.home.phone }

structure Both where
  «account.home» : User
  account : Account

def distinct (parent : Both) : UserDto :=
  { name := parent.«account.home».name, age := parent.account.home.age, email := parent.account.home.email, phone := parent.account.home.phone }
