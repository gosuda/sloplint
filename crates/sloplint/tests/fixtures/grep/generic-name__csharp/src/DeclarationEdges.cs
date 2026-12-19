namespace Billing.Settlement;

public interface IHandler
{
    void Handle(int entry);
}

public partial class Reconciler
{
    public partial void Process(int entry);
    public partial object Helper { get; }
}

public partial class Reconciler
{
    public partial void Process(int entry) { }
    public partial object Helper { get { return this; } }
}
