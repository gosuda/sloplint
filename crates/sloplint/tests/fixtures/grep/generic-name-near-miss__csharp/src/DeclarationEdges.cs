namespace Billing.Settlement;

interface IDispatcher
{
    void Handle(int entry);
}

public interface IBatchHandler : IHandler
{
    void IHandler.Handle(int entry) { }
}

public interface ICachedSource : ISource
{
    object ISource.Helper { get { return this; } }
}
