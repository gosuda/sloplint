namespace Billing.Ledgers
{
    partial class Batch
    {
        public void Process(int entry) { }
    }

    public partial class Batch
    {
    }

    public partial class Book<TEntry>
    {
        public partial class Page
        {
        }
    }
}

namespace Billing
{
    namespace Ledgers
    {
        partial class Book<TEntry>
        {
            partial class Page
            {
                public void Handle(int entry) { }
            }
        }
    }
}
