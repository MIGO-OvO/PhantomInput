#include <windows.h>
#include <wdf.h>
#include <vhf.h>

#include "PhantomVhf.h"
#include "HidDescriptor.h"

typedef struct _DEVICE_CONTEXT {
    VHFHANDLE VhfHandle;
} DEVICE_CONTEXT, *PDEVICE_CONTEXT;

WDF_DECLARE_CONTEXT_TYPE_WITH_NAME(DEVICE_CONTEXT, DeviceGetContext)

EVT_WDF_DRIVER_DEVICE_ADD PhantomEvtDeviceAdd;
EVT_WDF_OBJECT_CONTEXT_CLEANUP PhantomEvtDeviceCleanup;
EVT_WDF_IO_QUEUE_IO_DEVICE_CONTROL PhantomEvtIoDeviceControl;

NTSTATUS DriverEntry(
    _In_ PDRIVER_OBJECT DriverObject,
    _In_ PUNICODE_STRING RegistryPath
) {
    WDF_DRIVER_CONFIG config;
    WDF_DRIVER_CONFIG_INIT(&config, PhantomEvtDeviceAdd);
    return WdfDriverCreate(DriverObject, RegistryPath, WDF_NO_OBJECT_ATTRIBUTES, &config, WDF_NO_HANDLE);
}

NTSTATUS PhantomEvtDeviceAdd(
    _In_ WDFDRIVER Driver,
    _Inout_ PWDFDEVICE_INIT DeviceInit
) {
    UNREFERENCED_PARAMETER(Driver);

    WDF_OBJECT_ATTRIBUTES attrs;
    WDF_OBJECT_ATTRIBUTES_INIT_CONTEXT_TYPE(&attrs, DEVICE_CONTEXT);
    attrs.EvtCleanupCallback = PhantomEvtDeviceCleanup;

    WDFDEVICE device;
    NTSTATUS status = WdfDeviceCreate(&DeviceInit, &attrs, &device);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    status = WdfDeviceCreateDeviceInterface(device, &GUID_DEVINTERFACE_PHANTOM_VHF, NULL);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    WDF_IO_QUEUE_CONFIG queueConfig;
    WDF_IO_QUEUE_CONFIG_INIT_DEFAULT_QUEUE(&queueConfig, WdfIoQueueDispatchSequential);
    queueConfig.EvtIoDeviceControl = PhantomEvtIoDeviceControl;

    status = WdfIoQueueCreate(device, &queueConfig, WDF_NO_OBJECT_ATTRIBUTES, WDF_NO_HANDLE);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    VHF_CONFIG vhfConfig;
    VHF_CONFIG_INIT(
        &vhfConfig,
        WdfDeviceWdmGetDeviceObject(device),
        sizeof(g_PhantomHidReportDescriptor),
        (PUCHAR)g_PhantomHidReportDescriptor
    );
    vhfConfig.VendorID = 0x1D50;
    vhfConfig.ProductID = 0x6150;
    vhfConfig.VersionNumber = 0x0100;

    PDEVICE_CONTEXT ctx = DeviceGetContext(device);
    status = VhfCreate(&vhfConfig, &ctx->VhfHandle);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    return VhfStart(ctx->VhfHandle);
}

VOID PhantomEvtDeviceCleanup(_In_ WDFOBJECT Object) {
    PDEVICE_CONTEXT ctx = DeviceGetContext((WDFDEVICE)Object);
    if (ctx->VhfHandle != NULL) {
        VhfDelete(ctx->VhfHandle, TRUE);
        ctx->VhfHandle = NULL;
    }
}

static NTSTATUS SubmitVhfPacket(
    _In_ VHFHANDLE VhfHandle,
    _In_ UCHAR ReportId,
    _In_ PVOID Buffer,
    _In_ ULONG Length
) {
    HID_XFER_PACKET packet;
    packet.reportBuffer = (PUCHAR)Buffer;
    packet.reportBufferLen = Length;
    packet.reportId = ReportId;
    return VhfReadReportSubmit(VhfHandle, &packet);
}

VOID PhantomEvtIoDeviceControl(
    _In_ WDFQUEUE Queue,
    _In_ WDFREQUEST Request,
    _In_ size_t OutputBufferLength,
    _In_ size_t InputBufferLength,
    _In_ ULONG IoControlCode
) {
    UNREFERENCED_PARAMETER(OutputBufferLength);
    UNREFERENCED_PARAMETER(InputBufferLength);

    WDFDEVICE device = WdfIoQueueGetDevice(Queue);
    PDEVICE_CONTEXT ctx = DeviceGetContext(device);
    PVOID inBuf = NULL;
    size_t inLen = 0;
    NTSTATUS status = STATUS_INVALID_DEVICE_REQUEST;

    switch (IoControlCode) {
        case IOCTL_PHANTOM_SUBMIT_KBD:
            status = WdfRequestRetrieveInputBuffer(Request, sizeof(PHANTOM_KBD_REPORT), &inBuf, &inLen);
            if (NT_SUCCESS(status)) {
                status = SubmitVhfPacket(ctx->VhfHandle, 1, inBuf, sizeof(PHANTOM_KBD_REPORT));
            }
            break;
        case IOCTL_PHANTOM_SUBMIT_MOUSE_REL:
            status = WdfRequestRetrieveInputBuffer(Request, sizeof(PHANTOM_MOUSE_REL_REPORT), &inBuf, &inLen);
            if (NT_SUCCESS(status)) {
                status = SubmitVhfPacket(ctx->VhfHandle, 2, inBuf, sizeof(PHANTOM_MOUSE_REL_REPORT));
            }
            break;
        case IOCTL_PHANTOM_SUBMIT_MOUSE_ABS:
            status = WdfRequestRetrieveInputBuffer(Request, sizeof(PHANTOM_MOUSE_ABS_REPORT), &inBuf, &inLen);
            if (NT_SUCCESS(status)) {
                status = SubmitVhfPacket(ctx->VhfHandle, 3, inBuf, sizeof(PHANTOM_MOUSE_ABS_REPORT));
            }
            break;
        case IOCTL_PHANTOM_RELEASE_ALL: {
            PHANTOM_KBD_REPORT kbd = { 1, 0, 0, { 0 } };
            PHANTOM_MOUSE_REL_REPORT mouse = { 2, 0, 0, 0, 0 };
            status = SubmitVhfPacket(ctx->VhfHandle, 1, &kbd, sizeof(kbd));
            if (NT_SUCCESS(status)) {
                status = SubmitVhfPacket(ctx->VhfHandle, 2, &mouse, sizeof(mouse));
            }
            break;
        }
        default:
            break;
    }

    WdfRequestComplete(Request, status);
}
