namespace Billing.Ledgers
{
    public partial class Batch
    {
    }

    public partial class Book<TEntry>
    {
    }

    public partial class Outer
    {
        public partial class Page
        {
        }
    }

    internal partial class Vault
    {
        public partial class Page
        {
        }
    }

#if LEDGER_PUBLIC
    public partial class Gate
    {
    }
#endif
}

namespace Billing.Archive
{
    partial class Batch
    {
        public void Process(int entry) { }
    }
}

namespace Billing.Ledgers
{
    partial class Book
    {
        public void Handle(int entry) { }
    }

    public partial class Other
    {
        partial class Page
        {
            public void Manage(int entry) { }
        }
    }

    partial class Vault
    {
        partial class Page
        {
            public void Perform(int entry) { }
        }
    }

    partial class Gate
    {
        public void Handle(int entry) { }
    }
}
