/// Re-export the catalog under its imported name.
module Bridge {
  import Store::Catalog as Items from "../data/records"
  export Items.*
}
